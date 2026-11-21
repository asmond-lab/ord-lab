//! The two faces of [`WorldHost`]: the inherent helpers, and the native implementations
//! every handler body reaches.

use super::*;

impl WorldHost<'_> {
    /// FOUNDATION checkpoint 44: `IssueTargetOrder(d,"attack",target)` from an armed script dummy
    /// ([`Caps::dummy_attack`]) - the order the map's armed `hrif` children exist to receive.
    ///
    /// What is claimed, and on what evidence:
    ///
    /// * the **target** must be a body the episode simulates. The engine's attack order takes any
    ///   unit, but a swing at another script dummy is a damage term the port cannot land (it has no
    ///   body for it), so that case rolls back instead of answering true;
    /// * the dummy's **life** bounds the attack: `UnitApplyTimedLife` ends most of these dummies
    ///   (1-5 s at every site). One the script leaves without a timed life is not unbounded in the
    ///   engine either - it lives until it is removed, and the script's own `KillUnit`/`RemoveUnit`
    ///   sites are the ones the port does not run - so the channel's end is the episode's horizon
    ///   (`f64::INFINITY`), the reading checkpoint 39 took for an aura carrier with no timed life
    ///   ([`Caps::lasting_aura`]). The channel still ends the moment its target dies, and the
    ///   residual - a carrier taken away later by a removal the port does not dispatch - is the same
    ///   one that checkpoint recorded;
    /// * the **weapon** is the type's own row (resolved through the `w3u` parent chain,
    ///   [`ArmedDummy`]), and the interval is `ua1c / (1 + Σ Isx1)` - the same attack-speed fraction
    ///   the lane's army model applies;
    /// * the first swing is charged at the order and every interval after it. The engine's damage
    ///   point (`UnitWeapons.slk` `dmgpt1`) delays it into the animation; that field is not in the
    ///   port's base rows, and the lane's army attack takes the same reading (its `ready` clock
    ///   starts at 0), so the port stays with its own abstraction rather than inventing the
    ///   constant - recorded as a residual of this checkpoint;
    /// * no **chase**: the dummy stands where the script created it and a swing lands only while the
    ///   target is inside `ua1r` of that point. The engine would walk a dummy whose `uacq` exceeds
    ///   `ua1r` toward its target (the acquisition residual registered at Step43); the port has no
    ///   walk for a script body, so it understates rather than moves a body it cannot path.
    pub(crate) fn dummy_attack(&mut self, st: &mut VmState, caster_v: &Value, caster: &VmUnit, order: &str, a: &[Value]) -> Result<Value, VmError> {
        let armed = self.armed.get(&caster.type_id).cloned().expect("an armed type");
        let Some(target) = a.get(2).and_then(|v| self.world(st, v)).map(|w| w.body) else {
            return Err(VmError::Unsupported(format!("{order} from an armed dummy to a target that is not a world body")));
        };
        let until = match caster.timed_life {
            Some(life) => st.now + f64::from(life),
            None => f64::INFINITY,
        };
        let Some(index) = caster_v.handle().and_then(|h| match st.handles.get(h as usize) {
            Some(HandleObj::Unit(u)) => Some(*u),
            _ => None,
        }) else {
            return Err(st.rt("armed dummy order without a unit handle"));
        };
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        self.armed_ordered.insert(index);
        // FOUNDATION checkpoint 47: a bash row the dummy carries rides on the swing - the engine's
        // pre-damage listener (`engine-external:bash`). A type that carries more than one bash row
        // is refused rather than picking one.
        let bashes: Vec<BashSpec> = {
            let rows: Vec<i32> = caster.abilities.keys().copied().filter(|id| self.bashes.contains_key(id)).collect();
            match rows.as_slice() {
                [] => Vec::new(),
                [id] if self.caps.bash => vec![*self.bashes.get(id).expect("a bash row")],
                [id] => return Err(VmError::Unsupported(format!("bash {} on an armed dummy", rawcode(*id)))),
                _ if self.caps.multi_bash => rows.iter().map(|id| *self.bashes.get(id).expect("a bash row")).collect(),
                _ => return Err(VmError::Unsupported("two bash rows on an armed dummy".to_owned())),
            }
        };
        // FOUNDATION checkpoint 50: an `AIcb` row the dummy carries rides on the same swing - but only
        // on a swing the unit was **ordered** to make (Hive 340840: an orb effect does not apply to
        // a target the unit's own acquisition picked). A type that carries more than one orb row is
        // refused rather than picking one.
        let orb = {
            let rows: Vec<i32> = caster.abilities.keys().copied().filter(|id| self.orbs.contains_key(id)).collect();
            match rows.as_slice() {
                [] => None,
                [id] if self.caps.orb_corruption => Some(*self.orbs.get(id).expect("an orb row")),
                [id] => return Err(VmError::Unsupported(format!("orb {} on an armed dummy", rawcode(*id)))),
                _ => return Err(VmError::Unsupported("two orb rows on an armed dummy".to_owned())),
            }
        };
        // FOUNDATION checkpoint 52: a self-only attack-speed aura row the carrier holds (the map's
        // `A1CU`, an Endurance-Aura row with `aare` 1 and `atar` naming `self`) buffs the carrier's
        // own swing - the attack-speed fraction `Oae2` at the level the row is held at, applied the
        // way a `Isx1` item row is (`interval / (1 + Oae2)`).
        let self_aura = self.carrier_attack_speed(&caster.abilities);
        self.effects.push(Effect::ScriptAttack {
            unit: u64::from(index),
            type_id: caster.type_id,
            x: caster.x,
            y: caster.y,
            target,
            until,
            dmg: armed.dmg,
            dice: armed.dice,
            sides: armed.sides,
            interval: armed.interval(),
            self_attack_speed: self_aura,
            range: armed.range,
            bashes,
            orb,
            ordered: true,
        });
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 44: the fail-closed half of [`Caps::dummy_attack`]. Every armed dummy
    /// **created by this dispatch** must have been ordered to attack a body the episode can land a
    /// swing on; one left standing would be fighting on the engine's own acquisition, whose target
    /// choice no registered source states (the `uacq`-driven step `engine-external:jassdoc-acquire-range`
    /// documents only as "the value that a unit uses to choose targets to engage with", with no rule
    /// for the choice). Rolling the dispatch back is the honest answer: the alternative is a body
    /// that is on screen and dealing no damage, or one that deals damage to a target the port
    /// picked for it.
    pub(crate) fn check_armed(&mut self, st: &VmState) -> Result<(), VmError> {
        if !self.caps.dummy_attack {
            return Ok(());
        }
        // FOUNDATION checkpoint 49: the engine's own acquisition (`Caps::dummy_acquire`). With the
        // rule registered, a dummy the script never orders is no longer a rollback: it is a body
        // that acquires the candidate the engine would hand it, or - when no candidate passes -
        // a body that stands and does nothing, which is also what the engine does.
        if self.caps.dummy_acquire {
            return self.acquire_unordered_dummies(st);
        }
        // Only the bodies this dispatch created: the unit list is append-only and ordered by
        // creation time, so the scan walks back from the end and stops at the first older body -
        // the shape `collect_auras` takes, and what keeps the check O(this dispatch) rather than
        // O(every body the interpreter has ever made).
        let mut i = st.units.len();
        while i > 0 {
            i -= 1;
            let unit = &st.units[i];
            if unit.born != st.now {
                break;
            }
            if unit.host_key.is_some() || unit.removed || unit.dead {
                continue;
            }
            if !self.armed.contains_key(&unit.type_id) {
                continue;
            }
            if !self.armed_ordered.contains(&(i as u32)) {
                return Err(VmError::Unsupported(format!("armed dummy {} never ordered to attack", rawcode(unit.type_id))));
            }
        }
        Ok(())
    }

    /// FOUNDATION checkpoint 54: the attack-speed fraction a carrier's **own rows** give its swing.
    ///
    /// Two shapes, both applied as `interval / (1 + Σ)`: a self-only `AOae` row (`spell_self_auras`,
    /// checkpoint 52's `A1CU`) and, from checkpoint 54, a **friendly** `AOae` row whose `atar` names
    /// `self` - the map's `A0J8` 0.45, `A10J` 0.3 and `A0D1` 0.15, which cover the carrier itself
    /// before they cover anyone else. The area side of a friendly row is the episode's
    /// ([`Effect::Aura`] -> `EpisodeState::spell_aura_attack_speed`).
    fn carrier_attack_speed(&self, abilities: &BTreeMap<i32, i32>) -> f64 {
        let self_rows: f64 = if self.caps.self_attack_aura {
            abilities
                .iter()
                .filter_map(|(id, level)| {
                    let rows = self.self_auras.get(id)?;
                    let at = (*level as usize).saturating_sub(1).min(rows.len().saturating_sub(1));
                    Some(f64::from(rows[at]))
                })
                .sum()
        } else {
            0.0
        };
        let friendly: f64 = if self.caps.friendly_attack_aura {
            abilities
                .iter()
                .filter_map(|(id, _level)| self.auras.get(id).map(|spec| f64::from(spec.attack_speed)))
                .sum()
        } else {
            0.0
        };
        self_rows + friendly
    }

    /// FOUNDATION checkpoint 49: what the engine does with an armed unit that has no order -
    /// `CUnit.autoAcquireAttackTargets` over `AutoAttackTargetFinderEnum` (Warsmash, the
    /// reimplementation `engine-external:auto-acquire` registers).
    ///
    /// The enum walks the world's own unit list and takes the **first** body that passes every
    /// test; it does not compare distances, so "nearest" is not the engine's rule. The tests are:
    ///
    /// * *not allied* (`hasAlliance(..., PASSIVE)` false) and *not dead* and *not invulnerable* and
    ///   *not sleeping* - the four the enum names directly;
    /// * *inside the acquisition range* - `source.canReach(unit, acquisitionRange)`, the `uacq` the
    ///   armed row already carries ([`ArmedDummy::acquire`]);
    /// * *at least the type's minimum attack range away* - Warsmash reads that from the `minRange`
    ///   field with a 0 default, and the retail `Units/UnitData.slk` this tree ships
    ///   (`scratch/unitdata.slk`) has no `minRange` column, so the term is 0 for every type and no
    ///   `war3map.w3u` row writes `uamn` (the field's map name; 0 occurrences). It is therefore
    ///   stated rather than skipped: every distance is at least 0;
    /// * *targetable by the attack* - `unit.canBeTargetedBy(..., attack.getTargetsAllowed())`. The
    ///   target list is the base weapon row's `targs1` ([`crate::unit::BASE_WEAPON_TARGETS`],
    ///   checkpoint 56), read through the type's parent and applied with the same
    ///   [`targets_allow`] the script's casts use ([`Self::weapon_allows`]); a type whose parent is
    ///   outside the sixteen base rows has no stated list and is not admitted as an armed dummy at
    ///   all, so no dummy acquires by a list the port does not hold;
    /// * *not ethereal against a non-magic attack, not magic immune against a magic one* - no armed
    ///   dummy's weapon is magic or spells, and the port keeps an ethereal body's own state, so the
    ///   two exclusions collapse into the one check below.
    ///
    /// The target set is then the swing channel checkpoint 44 built ([`Effect::ScriptAttack`]): the
    /// swings land on the combat clock while the target is inside `ua1r` of the dummy's own point,
    /// and the dummy does not chase - the same no-chase residual that answer already carries.
    /// Checkpoint 56: the weapon's `targs1` test of the engine's acquisition
    /// (`unit.canBeTargetedBy(..., attack.getTargetsAllowed())`), which the port did not apply: a
    /// body the weapon's own target list excludes is not a candidate.
    ///
    /// [`targets_allow`] is the same predicate the script's casts use, so one body answers the
    /// same question whether a cast or a swing asks it. An empty list is the `_` row (no
    /// restriction). A body whose targeted-as words the port cannot resolve refuses rather than
    /// being admitted, and a word outside the table does the same - the fail-closed reading every
    /// other `targets_allow` caller takes.
    fn weapon_allows(&self, st: &VmState, owner: i32, w: &WorldUnit, armed: &ArmedDummy) -> bool {
        let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
        let ally = st.is_ally(owner, w.owner);
        matches!(targets_allow(&armed.targets, owner, w, ally, life > 0.405), Ok(true))
    }

    fn acquire_unordered_dummies(&mut self, st: &VmState) -> Result<(), VmError> {
        let mut i = st.units.len();
        while i > 0 {
            i -= 1;
            let unit = &st.units[i];
            if unit.born != st.now {
                break;
            }
            if unit.host_key.is_some() || unit.removed || unit.dead {
                continue;
            }
            let Some(armed) = self.armed.get(&unit.type_id).cloned() else { continue };
            if self.armed_ordered.contains(&(i as u32)) {
                continue;
            }
            // FOUNDATION checkpoint 50: the engine does not give this body a target at all when its
            // own rows say `Gho1` 0 (`ABILITY_BLF_AUTO_ACQUIRE_ATTACK_TARGETS`) - the map's `h04O`
            // (`A0DA`, `Apiv`). It stands where it was made and fights only when ordered.
            if self.caps.ghost_rows && !armed.auto_acquire {
                continue;
            }
            // FOUNDATION checkpoint 47's bash admission, unchanged: the swing carries the rows the
            // dummy holds. FOUNDATION checkpoint 52: a carrier may hold more than one bash row, and
            // the swing rolls each of them (`Caps::multi_bash`).
            let bashes: Vec<BashSpec> = {
                let rows: Vec<i32> = unit.abilities.keys().copied().filter(|id| self.bashes.contains_key(id)).collect();
                match rows.as_slice() {
                    [] => Vec::new(),
                    [id] if self.caps.bash => vec![*self.bashes.get(id).expect("a bash row")],
                    [id] => return Err(VmError::Unsupported(format!("bash {} on an armed dummy", rawcode(*id)))),
                    _ if self.caps.multi_bash => rows.iter().map(|id| *self.bashes.get(id).expect("a bash row")).collect(),
                    _ => return Err(VmError::Unsupported("two bash rows on an armed dummy".to_owned())),
                }
            };
            let (mut x, mut y, owner) = (unit.x, unit.y, unit.owner);
            let attack_order = order_id("attack");
            let mut chosen = None;
            // FOUNDATION checkpoint 55: the order's explicit `goalentity` is read **before** the
            // engine's own search ("The explicit `goalentity` remains the target while legal;
            // automatic target search is a separate path", `engine-external:attack-order`). While
            // the named body still stands and is a legal target the dummy keeps it; when it is gone
            // or illegal the engine would search again, which is the loop below.
            if unit.order == attack_order {
                if let Some(goal) = unit.order_target {
                    if let Some(w) = self.units.iter().find(|w| w.key == goal) {
                        let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
                        // Checkpoint 56: the weapon's own `targs1` filters the explicit target too -
                        // the engine keeps the `goalentity` "while legal", and a body the weapon's
                        // target list excludes is not legal.
                        if !st.is_ally(owner, w.owner) && life > 0.405 && self.weapon_allows(st, owner, w, &armed) {
                            chosen = Some(w.body);
                            x = unit.x;
                            y = unit.y;
                        }
                    }
                }
            }
            for w in self.units.iter() {
                if st.is_ally(owner, w.owner) || w.classes.contains("invulnerable") {
                    continue;
                }
                let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
                if life <= 0.405 {
                    continue;
                }
                if w.buffs.values().any(|b| b.active(st.now) && matches!(b.kind, BuffKind::Sleep)) {
                    continue;
                }
                if (w.x - x).powi(2) + (w.y - y).powi(2) > armed.acquire * armed.acquire {
                    continue;
                }
                if !self.weapon_allows(st, owner, w, &armed) {
                    continue;
                }
                chosen = Some(w.body);
                break;
            }
            let Some(target) = chosen else { continue };
            // The dummy stands where the script left it; the `mut` above only exists so the
            // goalentity branch and the search share one binding.
            let (x, y) = (x, y);
            let until = match unit.timed_life {
                Some(life) => st.now + f64::from(life),
                None => f64::INFINITY,
            };
            let orb = {
                let rows: Vec<i32> = unit.abilities.keys().copied().filter(|id| self.orbs.contains_key(id)).collect();
                match rows.as_slice() {
                    [] => None,
                    [id] if self.caps.orb_corruption => Some(*self.orbs.get(id).expect("an orb row")),
                    [id] => return Err(VmError::Unsupported(format!("orb {} on an armed dummy", rawcode(*id)))),
                    _ => return Err(VmError::Unsupported("two orb rows on an armed dummy".to_owned())),
                }
            };
            self.effects.push(Effect::ScriptAttack {
                unit: i as u64,
                type_id: unit.type_id,
                x,
                y,
                target,
                until,
                dmg: armed.dmg,
                dice: armed.dice,
                sides: armed.sides,
                // FOUNDATION checkpoint 54: the carrier's own attack-speed rows (a self-only `AOae`
                // row and a friendly one that covers it) divide the interval here too - the engine's
                // aura does not care whether the swing was ordered.
                interval: armed.interval(),
                self_attack_speed: self.carrier_attack_speed(&unit.abilities),
                range: armed.range,
                bashes,
                orb,
                // The engine's own acquisition picked this target, so the orb effect does not land
                // on the swings it starts (Hive 340840).
                ordered: false,
            });
        }
        Ok(())
    }

    pub(crate) fn world(&self, st: &VmState, v: &Value) -> Option<&WorldUnit> {
        let key = st.unit(v)?.host_key?;
        self.units.iter().find(|u| u.key == key)
    }

    pub(crate) fn xy(&self, st: &VmState, v: &Value) -> Result<(f32, f32, f32), VmError> {
        match st.unit(v) {
            // FOUNDATION checkpoint 36: a `SetUnitFacing`/`SetUnitFacingTimed` this dispatch made on a
            // world body answers the rest of the dispatch ([`Caps::body_facing`]).
            Some(u) => Ok((
                u.x,
                u.y,
                u.host_key.and_then(|key| self.facing_set.get(&key).copied()).unwrap_or(u.facing),
            )),
            None => Err(st.rt("unit read of a non-unit")),
        }
    }

    /// FOUNDATION checkpoint 26: an order to a **world body**. The map's only such site is `fPt`
    /// (`:5224`), the restore-the-previous-order helper every metamorphosis handler ends with:
    ///
    /// ```text
    /// function fPt takes unit VPt,unit HPt,integer BPt returns nothing
    ///   if BPt==0 or dPt>qPt or BPt==OrderId("holdposition") then
    ///     call IssueImmediateOrder(VPt,"holdposition")
    ///     return
    /// ```
    ///
    /// `VPt` is the attacker it was just handed (`GetAttacker()`, `:11075` `fft`, `:19436` `Pbt`),
    /// `HPt` the unit it attacked and `BPt` the attacker's current order captured a moment earlier.
    /// Since that read now answers 0 for an auto-acquired attack, the branch taken is
    /// `holdposition`.
    ///
    /// `holdposition` is the one order this port can honour on a body: a held unit stands and still
    /// attacks what is in range, and the port models no chase to cancel. So it is recorded as the
    /// body's order ([`Effect::Order`]); a read after it answers `holdposition`, exactly as `fPt`'s
    /// own `BPt==OrderId("holdposition")` branch expects. Every other order form stays unmodelled:
    /// in particular `IssueTargetOrder(body,"attack",…)` (the reachable alternative branch) and the
    /// point/immediate movement orders, which would need a per-body chase the port does not have.
    pub(crate) fn body_order(&mut self, st: &mut VmState, caster_v: &Value, name: &str, order: &str, a: &[Value]) -> Result<Value, VmError> {
        // A lane row walks under the port's lane model, not under an order (`WorldUnit::order`).
        let Some(w) = self.world(st, caster_v).map(|w| (w.body, w.key, w.order)) else {
            return Err(VmError::Unsupported(format!("{name} {order} to a world unit")));
        };
        let (body, key, held) = w;
        // FOUNDATION checkpoint 27: the one other order a body answers, and only under
        // `Caps::body_metamorphosis` ([`Self::metamorphosis`]).
        if name == "IssueImmediateOrder" && order == MORPH_ORDER && self.caps.body_metamorphosis {
            return self.metamorphosis(st, caster_v);
        }
        // FOUNDATION checkpoint 31: a body's own `berserk` (`Caps::body_berserk`), the cast
        // `:58499`/`:64830` end with after giving the body an `Absk` row.
        if name == "IssueImmediateOrder" && order == BERSERK_ORDER && self.caps.body_berserk {
            return self.berserk(st, caster_v);
        }
        // FOUNDATION checkpoint 31: `stop` on a body - "stop current action"
        // (`engine-external:jassdoc-order-ids`). The port issues no chase to a body, so the only
        // order it holds is the one the script itself wrote (checkpoint 26); clearing it is the
        // whole effect.
        if name == "IssueImmediateOrder" && order == "stop" && self.caps.stop_order {
            if let Some(u) = st.unit_mut(caster_v) {
                u.order = 0;
            }
            self.effects.push(Effect::Order { target: body, key, id: 0, goal: None });
            return Ok(Value::Bool(true));
        }
        // FOUNDATION checkpoint 55: `IssueTargetOrder(body,"attack",target)` - the explicit
        // `goalentity` the engine keeps while it is legal ("The explicit `goalentity` remains the
        // target while legal; automatic target search is a separate path",
        // `engine-external:attack-order`). What the port can do with it, and all it claims: the
        // order becomes the body's current order and its target is kept beside it, so a later read
        // in the same dispatch sees both. No number moves - the army's own attack on its lane target
        // is the episode's tick ([`crate::episode::RoundCombat`]), and the body is already aimed at
        // the body that struck it (`h06H`'s `rTt` orders the attacker at the unit it just hit).
        if (name == "IssueTargetOrder" || name == "IssueTargetOrderById") && order == "attack" && self.caps.body_attack_order {
            let target = a.get(2).cloned().unwrap_or(Value::Null);
            let goal = self.world(st, &target).map(|w| (w.body, w.key));
            let Some((goal_body, goal_key)) = goal else {
                return Err(VmError::Unsupported(format!("{name} {order} to a target that is not a world body")));
            };
            let id = order_id(order);
            if let Some(u) = st.unit_mut(caster_v) {
                u.order = id;
                u.order_target = Some(goal_key);
            }
            self.effects.push(Effect::Order { target: body, key, id, goal: Some(goal_body) });
            return Ok(Value::Bool(true));
        }
        if name != "IssueImmediateOrder" || order != "holdposition" {
            return Err(VmError::Unsupported(format!("{name} {order} to a world unit")));
        }
        match (held, body) {
            (Some(_), Body::Army(_) | Body::Stage) => {
                let id = order_id("holdposition");
                // The VM's own unit keeps the order too, so a read later in the same dispatch sees
                // what the engine would see (the episode stores it as well, for the next one).
                if let Some(u) = st.unit_mut(caster_v) {
                    u.order = id;
                }
                self.effects.push(Effect::Order { target: body, key, id, goal: None });
                Ok(Value::Bool(true))
            }
            _ => Err(VmError::Unsupported(format!("{name} {order} to a body with no modellable order"))),
        }
    }

    /// FOUNDATION checkpoint 27: `IssueImmediateOrder(u,"metamorphosis")` on a world body - the
    /// cast every metamorphosis handler ends with (`:11084`, `:19439`, `:25195`, `:30869`,
    /// `:52436`, `:70151`, `:76829`, and the two `:25371`/`:64678` bodies that order it on a unit
    /// they did not create), and the `IssueImmediateOrderById(u,OrderId("metamorphosis"))` form at
    /// seven of those ten sites (`Caps::order_ids` decodes the id to this same string).
    ///
    /// What the engine does, and what the port will therefore claim:
    ///
    /// * The order only exists when the unit **has the ability**: `AEme` is the only base with the
    ///   `metamorphosis` order, and an order for an ability the unit does not carry returns false
    ///   (`engine-external:metamorphosis-forms`). So a body without an `AEme` row answers
    ///   `Ok(false)` - the cast does not happen, and the script's `fPt` (`:5224`) runs anyway.
    /// * The cast swaps the unit's type to the **other side of that row's pair** ([`MorphLevel::normal`]
    ///   `Eme1` / [`MorphLevel::alternate`] `Emeu`): from the normal form it becomes the alternate
    ///   form for the row's duration, and from the alternate form the cast is the revert. The map's
    ///   own table of pairs (`Zco` `:13080-:13106`, `Co` `:85544-:85550`) is symmetric and its forms
    ///   carry the row on both sides, so the pair is all the port needs: a caster whose type is
    ///   neither is unmodelled rather than guessed. Six of the seven caster types are the `Eme1`
    ///   side, i.e. the normal form morphing into its alternate form.
    /// * The other form lasts `ahdu@level` seconds; **0 means until the ability is used again**
    ///   (`engine-external:metamorphosis-forms`). `adur` is the take-off hold - how long the unit
    ///   stands before the swap, not the morph's length; every one of the map's 15 rows sets it to
    ///   0, so a nonzero one is unmodelled instead of being treated as a duration. A caster that is
    ///   not a hero-type is unmodelled too: `ahdu` is the field both readings of the row give the
    ///   morph's length only for a hero (`engine-external:hive-hero-rawcode-case` is the port's rule
    ///   for which rawcodes are heroes), and every caster in this map's sampled handlers is one.
    /// * The cast costs `amcs@level` mana. With less mana than that the engine refuses the order
    ///   (false); with enough it pays it, so the body's mana is written through [`Effect::Mana`].
    /// * The new form brings its own abilities on top of the unit's own (`SpellLayer::forms`): the
    ///   VM unit's type and ability map are updated here so a read later in the same dispatch sees
    ///   the form, and the episode stores it ([`Effect::Morph`]) so the next dispatch does.
    ///
    /// The cast itself is instantaneous in the port (no cast animation, no turn time - the
    /// checkpoint-17 residual): the order is not left as the body's current order, because an
    /// instant cast has finished by the time anything could read it.
    pub(crate) fn metamorphosis(&mut self, st: &mut VmState, caster_v: &Value) -> Result<Value, VmError> {
        let Some(w) = self.world(st, caster_v).cloned() else {
            // No unit: the order goes nowhere (and the engine answers false).
            return Ok(Value::Bool(false));
        };
        // The order string is looked up among the unit's abilities, and the caster's type is what it
        // is *now*: the VM's own unit, so a second cast inside one dispatch - the map's pairs are
        // symmetric and both forms carry the row - reads the form the first cast produced.
        let (type_now, abilities_now, held): (i32, crate::jass_vm::AbilityMap, Option<(i32, i32)>) = {
            let Some(unit) = st.unit(caster_v) else {
                return Ok(Value::Bool(false));
            };
            let held = unit.abilities.iter().find(|(id, level)| **level >= 1 && self.morphs.contains_key(id)).map(|(id, level)| (*id, *level));
            (unit.type_id, unit.abilities.clone(), held)
        };
        let Some((ability, level)) = held else {
            return Ok(Value::Bool(false));
        };
        // `ahdu` is the field that carries the morph's length for a hero-type caster; a non-hero
        // caster's row would need the engine's other duration rule, which this port has not read, so
        // it rolls back instead of borrowing the hero number.
        if !crate::hero::is_hero_id(&rawcode(type_now)) {
            return Err(VmError::Unsupported(format!("metamorphosis of a non-hero body ({})", rawcode(type_now))));
        }
        let spec = self.morphs.get(&ability).cloned().expect("a morph row");
        if spec.order != MORPH_ORDER {
            // A row that renames its order would answer a different string; the port has not read
            // one, so it refuses rather than answering the wrong order's cast.
            return Err(VmError::Unsupported(format!("metamorphosis on a row whose order is {}", spec.order)));
        }
        let lv = spec.levels[(level.max(1) as usize - 1).min(spec.levels.len().saturating_sub(1))];
        if lv.take_off > 0.0 {
            return Err(VmError::Unsupported(format!("metamorphosis with a take-off hold of {}", lv.take_off)));
        }
        let to = if type_now == lv.normal {
            lv.alternate
        } else if type_now == lv.alternate {
            lv.normal
        } else {
            return Err(VmError::Unsupported(format!("metamorphosis from {} outside its own pair", rawcode(type_now))));
        };
        if to == 0 {
            return Err(VmError::Unsupported("metamorphosis to a level with no form unit".into()));
        }
        let Some(form_abilities) = self.forms.get(&to).cloned() else {
            return Err(VmError::Unsupported(format!("metamorphosis to {} whose abilities are not in w3u", rawcode(to))));
        };
        if lv.cost > 0.0 {
            // The row's mana cost: an unmodelled pool cannot be charged, and a pool that is short
            // refuses the order the way the engine does.
            let Some((mana, _max)) = w.mana else {
                return Err(VmError::Unsupported("metamorphosis mana cost on a body with no mana pool".into()));
            };
            let current = self.mana_set.get(&w.key).copied().unwrap_or(mana);
            if f64::from(current) + 1e-3 < f64::from(lv.cost) {
                return Ok(Value::Bool(false));
            }
            let left = (current - lv.cost).max(0.0);
            self.mana_set.insert(w.key, left);
            self.effects.push(Effect::Mana { target: w.body, value: left });
        }
        let until = if lv.duration > 0.0 { Some(st.now + f64::from(lv.duration)) } else { None };
        // The form's own abilities, then the unit's own levels on top (a hero keeps its learned
        // abilities through a morph; the form's own `uabi` is what it adds).
        if let Some(u) = st.unit_mut(caster_v) {
            u.type_id = to;
            let mut abilities = crate::jass_vm::AbilityMap::from(form_abilities);
            for (id, level) in abilities_now.iter() {
                abilities.insert(*id, *level);
            }
            u.abilities = abilities;
        }
        self.effects.push(Effect::Morph { target: w.body, key: w.key, from: type_now, to, until });
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 31: `IssueImmediateOrder(u,"berserk")` on a world body - the line
    /// `:58499` (`:64830` in the same function's other branch) runs one statement after
    /// `UnitAddAbility(u,A0A1)`, and `N3o` (:21011) is the A11Y phase machine's own, already modelled
    /// by `env`'s `A11Z` marks.
    ///
    /// What the engine does, and what the port therefore claims:
    ///
    /// * The order only exists when the unit **has the ability**: `Absk` is the base whose order is
    ///   `berserk`, and an order for an ability the unit does not carry returns false (the same rule
    ///   [`Self::metamorphosis`] uses). A body without an `Absk` row answers `Ok(false)`.
    /// * The cast is instant and targets nothing (`Absk`'s `targs1` is `_`): it lands the row's buff
    ///   on the caster for `adur` seconds, or `ahdu` on a hero ([`BerserkLevel`]).
    /// * While the buff lives the body takes `1 + bsk3` damage (see `EpisodeState::spell_damage_increase`
    ///   for where the episode reads it). `bsk1`/`bsk2` move the body's movement and attack speed;
    ///   the port has no term for either on this path, so a row that names one is refused rather
    ///   than silently dropped. Every `Absk` row in this map writes 0 for both (`A0A1`, `A11Z`,
    ///   `A08R`, `A1BD`, `A0FO`), and the one row that does not (`A11R`, `bsk2` 0.25) is never
    ///   ordered: the script's guard reads its level to *skip* the cast.
    /// * A row with no `abuf` is refused too: the episode keys a body's buffs by id, and an unnamed
    ///   berserk would collide with the unnamed stun a `dreadlordinferno` lands as id 0.
    pub(crate) fn berserk(&mut self, st: &mut VmState, caster_v: &Value) -> Result<Value, VmError> {
        let Some(w) = self.world(st, caster_v).cloned() else {
            return Ok(Value::Bool(false));
        };
        let held = st.unit(caster_v).and_then(|u| {
            u.abilities
                .iter()
                .find(|(id, level)| **level >= 1 && self.berserks.contains_key(id))
                .map(|(id, level)| (*id, *level))
        });
        let Some((ability, level)) = held else {
            return Ok(Value::Bool(false));
        };
        let spec = self.berserks.get(&ability).cloned().expect("a berserk row");
        if spec.order != BERSERK_ORDER {
            return Err(VmError::Unsupported(format!("berserk on a row whose order is {}", spec.order)));
        }
        if spec.buff == 0 {
            return Err(VmError::Unsupported(format!("berserk {} with no buff id", rawcode(ability))));
        }
        let lv = spec.levels[(level.max(1) as usize - 1).min(spec.levels.len().saturating_sub(1))];
        if lv.move_speed != 0.0 {
            return Err(VmError::Unsupported(format!("berserk with a movement-speed delta of {}", lv.move_speed)));
        }
        if lv.attack_speed != 0.0 {
            return Err(VmError::Unsupported(format!("berserk with an attack-speed delta of {}", lv.attack_speed)));
        }
        let dur = if w.classes.contains("hero") { lv.hero_dur } else { lv.dur };
        if dur <= 0.0 {
            return Err(VmError::Unsupported(format!("berserk with duration {dur}")));
        }
        let now = st.now;
        self.effects.push(Effect::Buff {
            target: w.body,
            key: w.key,
            id: spec.buff,
            buff: Buff { kind: BuffKind::Berserk { damage_taken: lv.damage_taken }, level, from: now, until: now + f64::from(dur) },
        });
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 31: the auras the dummies this dispatch created carry.
    ///
    /// The map's aura carrier is a `h0F5` dummy created at a point, given an [`AURA_BASE`] row and
    /// then a `UnitApplyTimedLife` (`:23556-:23558` `A0SK` 2 s, `:25216-:25218` `A0CH` 2 s,
    /// `:20659-:20661` `A0IA` 2.5 s, `:35187-:35189` `A14Z` 3 s, `:12759-:12762` `A0GF` 2 s, ...).
    /// The engine re-applies the aura to whatever is inside `aare` while the carrier lives, so what
    /// the episode keeps is the area and its expiry, not a buff on the units that happened to be
    /// inside it at the instant of the cast ([`Effect::Aura`]).
    ///
    /// Only the dummies **this dispatch** created are scanned: a dummy from an earlier dispatch is
    /// still in the VM (the port never expires a timed life), and its aura already expired with it,
    /// so re-emitting it would restart a slow the engine has long ended. Every carrier the map
    /// builds has a timed life, so one without is refused rather than given an unbounded aura.
    pub(crate) fn collect_auras(&mut self, st: &VmState) -> Result<(), VmError> {
        if !self.caps.dummy_aura {
            return Ok(());
        }
        let mut i = st.units.len();
        while i > 0 {
            i -= 1;
            let unit = &st.units[i];
            if unit.born != st.now {
                break;
            }
            if unit.host_key.is_some() || unit.removed || unit.dead {
                continue;
            }
            let rows: Vec<i32> = unit
                .abilities
                .iter()
                .filter(|(id, level)| **level >= 1 && self.auras.contains_key(id))
                .map(|(id, _)| *id)
                .collect();
            for id in rows {
                let spec = *self.auras.get(&id).expect("an aura row");
                // FOUNDATION checkpoint 38: an `AHad` armour aura is admitted only under its own
                // field, so the checkpoint-37 configuration keeps refusing a carrier that holds one.
                if spec.armor != 0.0 && !self.caps.armor_aura {
                    return Err(VmError::Unsupported(format!("aura {} on a dummy", rawcode(id))));
                }
                // FOUNDATION checkpoint 46: an `ACac` command aura is admitted only under its own
                // field, so the checkpoint-45 configuration keeps refusing a carrier that holds one.
                if spec.damage != 0.0 && !self.caps.dummy_command_aura {
                    return Err(VmError::Unsupported(format!("aura {} on a dummy", rawcode(id))));
                }
                // FOUNDATION checkpoint 54: a **friendly** attack-speed aura (`Oae1` 0, positive
                // `Oae2`) and the two regeneration bases are admitted only under their own fields,
                // so the checkpoint-53 configuration keeps refusing a carrier that holds one.
                if spec.attack_speed != 0.0 && !self.caps.friendly_attack_aura {
                    return Err(VmError::Unsupported(format!("aura {} on a dummy", rawcode(id))));
                }
                if (spec.life_regen != 0.0 || spec.mana_regen != 0.0) && !self.caps.dummy_regen_aura {
                    return Err(VmError::Unsupported(format!("aura {} on a dummy", rawcode(id))));
                }
                // FOUNDATION checkpoint 39: a carrier with **no** timed life. Checkpoints 31-38
                // refused one as "an unbounded area ... invented"; the engine's answer is not
                // unbounded, it is the carrier's own life - an aura is a per-unit state
                // (`docs/engine-external-evidence.md` `engine-external:aura-carrier-life`), and the
                // map ends the carriers it wants ended with `UnitApplyTimedLife` (:23556-:23558
                // `A0SK`, :25216-:25218 `A0CH`). A dummy the port created and never expires therefore
                // carries its aura for the episode's whole horizon, which is what
                // `f64::INFINITY` says exactly; nothing about the area, the channel or the row is
                // invented. What the port still cannot claim is the carrier being taken away later
                // (a `RemoveUnit`/`KillUnit` of it after the aura was read) - the residual is
                // recorded with the checkpoint. Under the checkpoint-38 configuration the refusal
                // stands, so the older column of the sample is unchanged.
                let until = match unit.timed_life {
                    Some(life) => {
                        let until = st.now + f64::from(life);
                        if until <= st.now {
                            continue;
                        }
                        until
                    }
                    None if self.caps.lasting_aura => f64::INFINITY,
                    None => {
                        return Err(VmError::Unsupported(format!("aura {} on a dummy with no timed life", rawcode(id))));
                    }
                };
                self.effects.push(Effect::Aura {
                    unit: i as u64,
                    source: AuraSource {
                        x: f64::from(unit.x),
                        y: f64::from(unit.y),
                        radius: f64::from(spec.radius),
                        move_speed: f64::from(spec.move_speed),
                        attack_speed: f64::from(spec.attack_speed),
                        armor: f64::from(spec.armor),
                        damage: f64::from(spec.damage),
                        life_regen: f64::from(spec.life_regen),
                        mana_regen: f64::from(spec.mana_regen),
                        until,
                    },
                });
            }
        }
        Ok(())
    }

    /// FOUNDATION checkpoint 47: the self-fired bolt of an `Apxf` row a script dummy carries
    /// ([`Caps::phoenix_fire`]). The carrier `XMt` (:33030) builds is a `h0F5` dummy at the
    /// attacker's own point, given `A08O` and a 1.2 s timed life, and the engine's ability fires by
    /// itself from then on - no order is involved.
    ///
    /// What is claimed, and on what evidence (`engine-external:phoenix-fire`): Warsmash's
    /// `CAbilityPhoenixFire.onTick` fires once per `acdn` at **every** unit inside `aare` that its
    /// `atar` allows and `canReach` covers, launching the carrier's first attack at it for `pxf1`.
    /// The port keeps the volley as a channel on the episode's own clock
    /// ([`crate::spell::Effect::PhoenixFire`]) from one `acdn` after the ability is written until
    /// the carrier's timed life ends, and prices each hit as the carrier's own attack (its `ua1t`
    /// through the parent chain, `DAMAGE_TYPE_NORMAL`).
    ///
    /// Fail-closed on three shapes: a row that carries `pxf2` (the damage-per-second column the
    /// implementation above does not use, so the port cannot say how it would apply), a row with no
    /// cooldown, radius or initial damage, and a carrier with no timed life (nothing in the engine
    /// ends its fire, and the episode's horizon would be the port's choice rather than the map's).
    pub(crate) fn collect_phoenix_fires(&mut self, st: &VmState) -> Result<(), VmError> {
        if !self.caps.phoenix_fire {
            return Ok(());
        }
        let mut i = st.units.len();
        while i > 0 {
            i -= 1;
            let unit = &st.units[i];
            if unit.born != st.now {
                break;
            }
            if unit.host_key.is_some() || unit.removed || unit.dead {
                continue;
            }
            let rows: Vec<i32> = unit
                .abilities
                .iter()
                .filter(|(id, level)| **level >= 1 && self.phoenix_fires.contains_key(id))
                .map(|(id, _)| *id)
                .collect();
            for id in rows {
                let spec = *self.phoenix_fires.get(&id).expect("a phoenix row");
                if spec.damage_per_second != 0.0 {
                    return Err(VmError::Unsupported(format!("phoenix fire {} damage per second", rawcode(id))));
                }
                if spec.initial_damage <= 0.0 || spec.radius <= 0.0 || spec.cooldown <= 0.0 {
                    return Err(VmError::Unsupported(format!("phoenix fire {} with no volley", rawcode(id))));
                }
                let until = match unit.timed_life {
                    Some(life) => st.now + f64::from(life),
                    // FOUNDATION checkpoint 50: a carrier the script gives no timed life fires until
                    // the episode's horizon - the reading checkpoint 44's `dummy_attack` and
                    // checkpoint 39's aura carrier already take for the same shape ("a dummy with no
                    // timed life runs to the episode's horizon"). The map's `e01C` is exactly that:
                    // `RGo` :25932 creates it, plays its death animation and never walks it, kills it
                    // or gives it a life, so the engine keeps it (and its volley) for the rest of the
                    // game.
                    None if self.caps.phoenix_no_life => f64::INFINITY,
                    None => return Err(VmError::Unsupported(format!("phoenix fire {} on a dummy with no timed life", rawcode(id)))),
                };
                if until <= st.now {
                    continue;
                }
                self.effects.push(Effect::PhoenixFire {
                    unit: i as u64,
                    type_id: unit.type_id,
                    x: unit.x,
                    y: unit.y,
                    radius: spec.radius,
                    from: st.now,
                    until,
                    interval: f64::from(spec.cooldown),
                    amount: spec.initial_damage,
                });
            }
        }
        Ok(())
    }

    /// FOUNDATION checkpoint 17: an order to a dummy. The engine looks the order string up among
    /// the unit's abilities; a unit-target cast is validated against the level's targets allowed
    /// (Hive "Targets Allowed - Categorized", thread 370653: AND across categories, OR within one,
    /// a category with no flag takes its default; the alliance read is the caster owner's view,
    /// Warsmash `CUnit.canBeTargetedBy`) and the order returns false when it is rejected. A cast
    /// that would need what the port does not model (mana, walking into range, missile travel,
    /// damage, a buff on a body that cannot carry it) is unmodelled.
    pub(crate) fn order(&mut self, st: &mut VmState, name: &str, a: &[Value]) -> Result<Value, VmError> {
        let caster_v = a.first().cloned().unwrap_or(Value::Null);
        let Some(caster) = st.unit(&caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let order = a.get(1).map(Value::string).unwrap_or_default();
        if caster.host_key.is_some() {
            if self.caps.body_order {
                return self.body_order(st, &caster_v, name, &order, a);
            }
            return Err(VmError::Unsupported(format!("{name} {order} to a world unit")));
        }
        if caster.removed {
            return Ok(Value::Bool(false));
        }
        // FOUNDATION checkpoint 44: an armed script dummy ordered to attack a world body - the
        // `IssueTargetOrder(d,"attack",target)` every armed-`hrif` handler ends with (`eFF` :49934,
        // `qFF` :65406, `vUF` :73930, `put` :65057, ...). The engine's attack loop is what the port
        // models here; the recording is [`Effect::ScriptAttack`] and the swings are charged on the
        // combat clock.
        if self.caps.dummy_attack && matches!(order.as_str(), "attack" | "attackonce") && self.armed.contains_key(&caster.type_id) {
            return self.dummy_attack(st, &caster_v, &caster, &order, a);
        }
        // FOUNDATION checkpoint 31: `stop` on a dummy - the engine's "stop current action"
        // (`engine-external:jassdoc-order-ids`). A dummy the port never gives a movement order has
        // no action to interrupt, so clearing the order a script wrote is the whole effect, and the
        // order answers true the way a generic order every unit has does.
        if order == "stop" && self.caps.stop_order {
            if let Some(u) = st.unit_mut(&caster_v) {
                u.order = 0;
            }
            return Ok(Value::Bool(true));
        }
        // FOUNDATION checkpoint 46: `holdposition` on a dummy - the order `fPt` (:5224-:5239) gives
        // the `XVt` body's `h0F5` dummy. Checkpoint 26's rule for a world body holds unchanged (a
        // held unit stands and still attacks what is in range, and the port models no chase to
        // cancel); the order is kept on the VM's own dummy, so a `GetUnitCurrentOrder` read later in
        // the same dispatch answers it.
        if order == "holdposition" && self.caps.dummy_order_hold {
            let id = order_id("holdposition");
            if let Some(u) = st.unit_mut(&caster_v) {
                u.order = id;
            }
            return Ok(Value::Bool(true));
        }
        let held = caster.abilities.iter().find_map(|(id, level)| self.casts.get(id).filter(|s| s.order == order).map(|s| (s.clone(), *level)));
        let Some((spec, level)) = held else {
            // FOUNDATION checkpoint 32: a dummy that carries an order-only active answered with
            // `false` would tell the script the cast happened when the port dropped its whole
            // effect (a `carrionswarm` wave of 6000 is the `ioF`/`fvo` shape). So an order naming a
            // row the unit carries and the port does not model rolls back - the same ground the
            // static gate uses for a base it cannot cast.
            if self.caps.dummy_order_only && caster.abilities.keys().any(|id| self.order_only_rows.get(id) == Some(&order)) {
                return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
            }
            // FOUNDATION checkpoint 52: `move` to a point - the engine walks the dummy there at its
            // own speed (`Caps::dummy_march`). The order stands on the VM unit and the walk is
            // charged on the game clock ([`VmState::advance_marches`]); a dummy whose speed is 0
            // has no walk to charge and keeps standing where it was, which is what the engine does
            // with a speed-0 unit.
            if self.caps.dummy_march && matches!(order.as_str(), "move" | "smart") {
                let point = match (a.get(2), a.get(3)) {
                    (Some(point), None) => st.location(point),
                    (Some(px), Some(py)) => Some((px.real(), py.real())),
                    _ => None,
                };
                let Some((tx, ty)) = point else {
                    return Err(VmError::Unsupported(format!("{name} {order} without a point")));
                };
                let speed = caster.move_speed.or_else(|| self.speeds.get(&caster.type_id).copied());
                let Some(speed) = speed else {
                    return Err(VmError::Unsupported(format!("{name} {order} of a type with no speed")));
                };
                if let Some(index) = caster_v.handle().and_then(|h| match st.handles.get(h as usize) {
                    Some(HandleObj::Unit(u)) => Some(*u),
                    _ => None,
                }) {
                    if f64::from(speed) > 0.0 {
                        st.marches.insert(
                            index,
                            crate::jass_vm::March {
                                from: (caster.x, caster.y),
                                to: (tx, ty),
                                speed: f64::from(speed),
                                start: st.now,
                            },
                        );
                    }
                }
                if let Some(u) = st.unit_mut(&caster_v) {
                    u.order = order_id(&order);
                }
                return Ok(Value::Bool(true));
            }
            // The base orders every unit answers (`Amov`/`Aatk`/`Ahld`) would move the dummy.
            if matches!(order.as_str(), "move" | "smart" | "attack" | "patrol" | "holdposition" | "stop" | "attackground") {
                return Err(VmError::Unsupported(format!("{name} {order} to a dummy")));
            }
            return Ok(Value::Bool(false));
        };
        // FOUNDATION checkpoint 30: an `AUin` row is a **point** cast (`IssuePointOrder`/
        // `IssuePointOrderLoc`; the by-id form is decoded to those before this arm). Every other
        // base here is a unit-target spell, and a point order for one of them is rejected.
        // FOUNDATION checkpoint 35: an `AHtb` row is modelled only behind [`Caps::thunderbolt`];
        // under an earlier configuration the order keeps the checkpoint-32 refusal (the same
        // string, so the census key a measurement reads does not move).
        if (spec.kind == CastKind::Thunderbolt && !self.caps.thunderbolt)
            || (spec.kind == CastKind::CarrionSwarm && !self.caps.carrion_wave)
        {
            return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
        }
        // FOUNDATION checkpoint 45: the six payloads this checkpoint adds, each behind its own
        // [`Caps`] field. Under an earlier configuration they keep the checkpoint-32 refusal (the
        // same string, so the census key a measurement reads does not move).
        if spec.kind.order_payload() && !self.caps.order_payloads {
            return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
        }
        // FOUNDATION checkpoint 47: the two cast bases this checkpoint prices. Under an earlier
        // configuration they keep the same refusal string, so a measurement's census key does not
        // move.
        if (spec.kind == CastKind::Sleep && !self.caps.sleep) || (spec.kind == CastKind::Banish && !self.caps.banish) {
            return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
        }
        // FOUNDATION checkpoint 48: the `Asds` self-destruct, behind its own [`Caps`] field. Under an
        // earlier configuration it keeps the same refusal string, so a measurement's census key does
        // not move.
        if spec.kind == CastKind::SelfDestruct && !self.caps.self_destruct {
            return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
        }
        // FOUNDATION checkpoint 52: the `Aprg` purge, behind its own [`Caps`] field. Under an earlier
        // configuration it keeps the checkpoint-32 refusal string, so a measurement's census key does
        // not move.
        if spec.kind == CastKind::Purge && !self.caps.purge {
            return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
        }
        // FOUNDATION checkpoint 55: the five bases this checkpoint prices, each behind its own
        // [`Caps`] field. Under an earlier configuration they keep the checkpoint-32 refusal string
        // (`dummy_order_only`'s, which is the wall they stood on), so a measurement's census key does
        // not move.
        let cp55 = match spec.kind {
            CastKind::Stampede => self.caps.stampede,
            CastKind::ClusterRockets => self.caps.cluster_rockets,
            CastKind::Silence => self.caps.silence,
            CastKind::BattleRoar => self.caps.battle_roar,
            CastKind::ForkedLightning => self.caps.forked_lightning,
            _ => true,
        };
        if !cp55 {
            return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
        }
        // FOUNDATION checkpoint 45: an **immediate** cast names no target: the payload is the area
        // around the caster itself (`fanofknives`, `howlofterror`, `roar`).
        if spec.kind.is_immediate() {
            return if matches!(name, "IssueImmediateOrder" | "IssueImmediateOrderById") {
                self.radial(st, &caster_v, &caster, &order, &spec, level)
            } else {
                Ok(Value::Bool(false))
            };
        }
        if spec.kind.is_point() {
            let point_order = matches!(name, "IssuePointOrder" | "IssuePointOrderLoc");
            match spec.kind {
                CastKind::Inferno if self.caps.inferno => {
                    return if point_order { self.inferno(st, &caster_v, &order, &spec, level, a) } else { Ok(Value::Bool(false)) };
                }
                CastKind::CarrionSwarm if self.caps.carrion_wave => {
                    return if point_order { self.carrion_wave(st, &caster_v, &order, &spec, level, a) } else { Ok(Value::Bool(false)) };
                }
                // FOUNDATION checkpoint 52: a blizzard whose waves deal nothing - the shape both of
                // the map's cast rows have ([`Caps::blizzard`]). A damaging row keeps the
                // checkpoint-32 refusal, which is the arm below.
                // FOUNDATION checkpoint 55: a row whose `Hbz2` is non-zero is a cast of waves, each
                // `Hbz2` inside `aare`, `acas` apart, capped per wave by `Hbz6` and multiplied by
                // `Hbz4` on a building ([`Caps::blizzard_damage`], `engine-external:blizzard-waves`).
                CastKind::Blizzard if self.caps.blizzard => {
                    if !point_order {
                        return Ok(Value::Bool(false));
                    }
                    let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
                    if lv.cost > 0.0 {
                        return Err(VmError::Unsupported(format!("{order} mana cost")));
                    }
                    if lv.wave_damage == 0.0 && lv.wave_dot == 0.0 && lv.max_wave_damage == 0.0 {
                        // The zero-damage shape the two cast rows have: the cast answers true and
                        // changes no number.
                        if let Some(u) = st.unit_mut(&caster_v) {
                            u.order = order_id(&order);
                        }
                        return Ok(Value::Bool(true));
                    }
                    if !self.caps.blizzard_damage {
                        return Err(VmError::Unsupported(format!("{order} damage")));
                    }
                    return self.blizzard(st, &caster_v, &order, &spec, lv, a);
                }
                // FOUNDATION checkpoint 55: the three point casts the last thirteen walls needed.
                CastKind::Stampede if self.caps.stampede => {
                    return if point_order { self.stampede(st, &caster_v, &order, &spec, level, a) } else { Ok(Value::Bool(false)) };
                }
                CastKind::ClusterRockets if self.caps.cluster_rockets => {
                    return if point_order { self.cluster_rockets(st, &caster_v, &order, &spec, level, a) } else { Ok(Value::Bool(false)) };
                }
                CastKind::Silence if self.caps.silence => {
                    return if point_order { self.silence(st, &caster_v, &order, &spec, level, a) } else { Ok(Value::Bool(false)) };
                }
                _ => return Err(VmError::Unsupported(format!("{name} {order} to a dummy"))),
            }
        }
        let target_v = a.get(2).cloned().unwrap_or(Value::Null);
        let Some(target) = st.unit(&target_v).cloned() else { return Ok(Value::Bool(false)) };
        let Some(w) = target.host_key.and_then(|k| self.units.iter().find(|u| u.key == k)).cloned() else {
            // Every script dummy carries `Aloc` (Locust), which no order can target.
            return Ok(Value::Bool(false));
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        let ally = st.is_ally(caster.owner, w.owner);
        let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
        match targets_allow(&lv.targets, caster.owner, &w, ally, life > 0.405) {
            Ok(true) => {}
            Ok(false) => return Ok(Value::Bool(false)),
            Err(e) => return Err(VmError::Unsupported(e)),
        }
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        // FOUNDATION checkpoint 48: an `Asds` cast's payload is the area around the **caster** - the
        // ordered body is only the engine's targeting check (`canBeTargetedBy`), which the
        // `targets_allow` arm above already answered. The engine also checks the ability's cast
        // range, which for this row is the base `Asds` row's `aran` that this tree does not ship
        // (`engine-external:self-destruct` states that residual); the arm therefore returns here,
        // before the distance check, rather than refusing every cast on a number it does not hold.
        if spec.kind.caster_centred() && self.caps.self_destruct {
            return self.self_destruct(st, &caster_v, &caster, &order, &spec, level);
        }
        let dist = ((w.x - caster.x).powi(2) + (w.y - caster.y).powi(2)).sqrt();
        if dist > lv.range {
            // FOUNDATION checkpoint 52: a unit-target order past `aran` is the point order's shape
            // once more - the engine walks a caster into range and casts there, and a caster that
            // cannot move never arrives, so the order stands and the cast never happens
            // ([`Caps::cast_range_stand`]). A moving caster keeps refusing (no unit-target walk is
            // priced), and so does a row with no cast range at all.
            if self.caps.cast_range_stand && lv.range > 0.0 {
                match self.speeds.get(&caster.type_id).copied() {
                    Some(speed) if speed <= 0.0 => {
                        if let Some(u) = st.unit_mut(&caster_v) {
                            u.order = order_id(&order);
                        }
                        return Ok(Value::Bool(true));
                    }
                    _ => {}
                }
            }
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        let hero = w.classes.contains("hero");
        let now = st.now;
        // FOUNDATION checkpoint 52: `Aprg`'s payload, from the reference contract registered as
        // `engine-external:purge`: the dispel loop, then the row's own slow on a **hostile** body.
        if spec.kind == CastKind::Purge {
            return self.purge(st, &caster_v, &caster, &order, &spec, lv, level, &w, &target_v, hero);
        }
        // FOUNDATION checkpoint 45: the three unit-target payloads that are not a buff template -
        // a chain of damage, an acid cast's three numbers, and an armour cut with no damage.
        match spec.kind {
            CastKind::ChainLightning => {
                return self.chain_lightning(st, &caster_v, &caster, &order, &spec, lv, w.clone());
            }
            // FOUNDATION checkpoint 55: a forked wave - the carrion wave's corridor with a target
            // count instead of a damage cap, aimed at the ordered body's point
            // ([`CastKind::ForkedLightning`]).
            CastKind::ForkedLightning if self.caps.forked_lightning => {
                return self.forked_lightning(st, &caster_v, &caster, &order, &spec, lv, &w);
            }
            CastKind::AcidBomb => {
                return self.acid_bomb(st, &caster_v, &order, &spec, lv, &w, hero);
            }
            CastKind::FaerieFire => {
                return self.faerie_fire(st, &caster_v, &caster, &order, lv, &w, hero);
            }
            _ => {}
        }
        // FOUNDATION checkpoint 40: the row's own damage, landed on the target when the cast's
        // payload lands. `engine-external:ability-damage-type` is the source: an ability's damage is
        // `ATTACK_TYPE_NORMAL` ("Spells", common.j :27294) with a damage type of the "masterful"
        // family its base carries - `Awfb` fire, `AHtb` sonic (Hive 316271) - none of which armour
        // reduces, so `spell_damage` applies the defence-type bonus and no armour multiplier.
        // What the port does not schedule: the bolt's flight. The stun lands at `now + travel`
        // ([`Buff::from`]) and the damage lands with the dispatch; a residual recorded rather than
        // guessed at.
        let bolt_damage = |host: &mut Self, lv: &CastLevel| {
            let damage_type = spec.kind.ability_damage_type();
            if lv.data_a > 0.0 {
                host.damage(w.body, lv.data_a, ATTACK_TYPE_SPELLS, damage_type);
            }
        };
        let (id, kind, dur) = match spec.kind {
            CastKind::Firebolt => {
                if lv.data_a > 0.0 && !self.caps.bolt_damage {
                    return Err(VmError::Unsupported("firebolt damage".into()));
                }
                if matches!(w.body, Body::Army(_)) {
                    return Err(VmError::Unsupported("stun on an army unit".into()));
                }
                bolt_damage(self, lv);
                (lv.buff, BuffKind::Stun, if hero { lv.hero_dur } else { lv.dur })
            }
            CastKind::FrostArmor => {
                if !matches!(w.body, Body::Army(_)) || lv.buff == 0 {
                    return Err(VmError::Unsupported("frost armor off the army".into()));
                }
                (lv.buff, BuffKind::FrostArmor { armor: lv.data_b }, lv.data_a)
            }
            CastKind::Bloodlust => {
                if !matches!(w.body, Body::Army(_)) || lv.buff == 0 || lv.data_b != 0.0 {
                    return Err(VmError::Unsupported("bloodlust off the army or with move speed".into()));
                }
                (lv.buff, BuffKind::Bloodlust { attack_speed: lv.data_a }, if hero { lv.hero_dur } else { lv.dur })
            }
            CastKind::Slow => {
                // Lane rows walk (the move part applies); no lane or stage body attacks in the
                // port, so the attack part has nothing to slow. An army target would need both.
                if matches!(w.body, Body::Army(_)) || lv.buff == 0 {
                    return Err(VmError::Unsupported("slow on the army".into()));
                }
                (lv.buff, BuffKind::Slow { move_speed: lv.data_a, attack_speed: lv.data_b }, if hero { lv.hero_dur } else { lv.dur })
            }
            // A point cast never reaches this path (the `order` arm returns before it).
            CastKind::Inferno | CastKind::CarrionSwarm | CastKind::Blizzard | CastKind::Stampede | CastKind::ClusterRockets | CastKind::Silence => {
                return Err(VmError::Unsupported(format!("{order} needs a point")));
            }
            // FOUNDATION checkpoint 45: the six payloads return above, each from its own arm - an
            // immediate cast before the target lookup, a unit-target one after the shared checks.
            // FOUNDATION checkpoint 55: `battleroar` is an immediate cast (the `radial` arm) and
            // `forkedlightning` a corridor that returns above; neither reaches this table.
            CastKind::FanOfKnives | CastKind::ChainLightning | CastKind::AcidBomb | CastKind::FaerieFire | CastKind::HowlOfTerror | CastKind::Roar | CastKind::BattleRoar | CastKind::ForkedLightning => {
                return Err(VmError::Unsupported(format!("{order} needs its own payload")));
            }
            // FOUNDATION checkpoint 52: the purge returns above, before this table (its payload is
            // the dispel loop plus its own slow, not a buff template).
            CastKind::Purge => {
                return Err(VmError::Unsupported(format!("{order} needs its own payload")));
            }
            // FOUNDATION checkpoint 48: a self-destruct's payload returns above, beside the cost
            // check (it is centred on the caster, not on this body).
            CastKind::SelfDestruct => {
                return Err(VmError::Unsupported(format!("{order} needs its own payload")));
            }
            // FOUNDATION checkpoint 47: a sleep is a stun whose duration is the row's own `Usl1`
            // (else the ability's `adur`/`ahdu`); a banish is the ethereal state for `adur`/`ahdu`.
            // Neither deals damage, so neither needs the bolt typing above.
            CastKind::Sleep => {
                let dur = if lv.stun_duration > 0.0 {
                    lv.stun_duration
                } else if hero {
                    lv.hero_dur
                } else {
                    lv.dur
                };
                (lv.buff, BuffKind::Sleep, dur)
            }
            CastKind::Banish => {
                let dur = if hero { lv.hero_dur } else { lv.dur };
                (lv.buff, BuffKind::Ethereal { move_speed: lv.move_speed_slow }, dur)
            }
            // FOUNDATION checkpoint 35: `AHtb`'s stun, the `Awfb` shape. A row that carries no
            // damage is the whole payload; checkpoint 40 lands a row's `Htb1` damage as the
            // firebolt above does (the bolt's own damage typing is the same source). A target whose
            // body is the army stays unmodelled: the port models no stun on an army body.
            CastKind::Thunderbolt => {
                if lv.data_a > 0.0 && !self.caps.bolt_damage {
                    return Err(VmError::Unsupported("thunderbolt damage".into()));
                }
                if matches!(w.body, Body::Army(_)) {
                    return Err(VmError::Unsupported("stun on an army unit".into()));
                }
                bolt_damage(self, lv);
                (lv.buff, BuffKind::Stun, if hero { lv.hero_dur } else { lv.dur })
            }
        };
        if dur <= 0.0 {
            return Err(VmError::Unsupported(format!("{order} with duration {dur}")));
        }
        // Warsmash `CAbilityThunderBolt`: the bolt is a homing missile at `amsp`; it lands after
        // the travel time (the base `Awfb` missile speed is not in the extracted CASC tables, so
        // a bolt that has to travel without an `amsp` is unmodelled). The other bases land at once.
        let travel = match spec.kind {
            CastKind::Firebolt | CastKind::Thunderbolt if dist > 1.0 => match spec.missile_speed {
                Some(s) if s > 0.0 => f64::from(dist / s),
                _ => return Err(VmError::Unsupported(format!("{order} missile without amsp"))),
            },
            _ => 0.0,
        };
        let buff = Buff { kind, level: level.max(1), from: now + travel, until: now + travel + f64::from(dur) };
        self.buff_set.entry(w.key).or_default().insert(id, Some(buff));
        if id != 0 && travel == 0.0 {
            if let Some(u) = st.unit_mut(&target_v) {
                u.abilities.insert(id, buff.level);
            }
        }
        // FOUNDATION checkpoint 22: the dummy's current order is the order it just accepted
        // (`GetUnitCurrentOrder`, common.j :19184). Residual: the engine clears it when the cast
        // finishes and this port leaves it, so a later read of a dummy that has finished casting
        // still sees the order it cast.
        if let Some(u) = st.unit_mut(&caster_v) {
            u.order = order_id(&order);
        }
        self.effects.push(Effect::Buff { target: w.body, key: w.key, id, buff });
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 52: an `Aprg` purge ([`CastKind::Purge`]).
    ///
    /// What the cast does (`engine-external:purge`): it strips every timed status the target
    /// carries, then - only on a **hostile** target - it holds the body's movement to the row's own
    /// `Prg1` factor for `adur`/`ahdu`, preceded by a `Prg4`-second immobilize. The port lands the
    /// strip as the [`Effect::Unbuff`] the `UnitRemoveBuffs` arm already produces (both polarities;
    /// the positive buffs the port does not hold as [`Buff`]s are the answer's named residual) and
    /// the slow as [`BuffKind::Purge`], whose recovery the lane walk reads against the clock.
    ///
    /// A row whose `Prg3` is non-zero damages a **summoned** body; the port classifies no body as
    /// summoned, so such a row refuses rather than dropping the damage.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn purge(
        &mut self,
        st: &mut VmState,
        caster_v: &Value,
        caster: &VmUnit,
        order: &str,
        // The purge prices itself from `lv`/`w` only; the row's own spec is unused here.
        _spec: &CastSpec,
        lv: &CastLevel,
        level: i32,
        w: &WorldUnit,
        target_v: &Value,
        hero: bool,
    ) -> Result<Value, VmError> {
        if lv.data_b != 0.0 {
            return Err(VmError::Unsupported(format!("{order} of a summoned unit's damage")));
        }
        let now = st.now;
        // The dispel loop: every timed status the port holds on the body goes, both polarities.
        let held: Vec<i32> = w.buffs.iter().filter(|(_, b)| b.active(now)).map(|(id, _)| *id).collect();
        for id in held {
            self.buff_set.entry(w.key).or_default().insert(id, None);
            if id != 0 {
                if let Some(u) = st.unit_mut(target_v) {
                    u.abilities.remove(&id);
                }
            }
        }
        self.effects.push(Effect::Unbuff { target: w.body, key: w.key, positive: true, negative: true });
        // The movement hold, on a hostile body only: `Prg1` above 1 is a remaining-speed divisor,
        // a value in (0,1] a remaining-speed fraction, and 0 or less a full stop
        // (`engine-external:purge`'s reading of the ubertip's "factor of DataA").
        if !st.is_ally(caster.owner, w.owner) {
            let initial = if lv.data_a > 1.0 {
                1.0 - 1.0 / lv.data_a
            } else if lv.data_a > 0.0 {
                1.0 - lv.data_a
            } else {
                1.0
            };
            let dur = if hero { lv.hero_dur } else { lv.dur };
            if dur <= 0.0 {
                return Err(VmError::Unsupported(format!("{order} with duration {dur}")));
            }
            let buff = Buff {
                kind: BuffKind::Purge { initial, pause: lv.pause },
                level: level.max(1),
                from: now,
                until: now + f64::from(dur),
            };
            self.buff_set.entry(w.key).or_default().insert(lv.buff, Some(buff));
            self.effects.push(Effect::Buff { target: w.body, key: w.key, id: lv.buff, buff });
        }
        // The dummy's current order is the one it just accepted (the shape every cast arm takes).
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 30: an `AUin` point cast from a script dummy (see
    /// [`CastKind::Inferno`]).
    ///
    /// What the engine does at the ordered point (`engine-external:inferno`): `S_InfernoLand`
    /// damages every enemy in `Area` by `DataA` and stuns them for `Dur` (`HeroDur` on a hero), then
    /// summons `UnitID` with `DataB` seconds of timed life, after `DataC` seconds of impact delay.
    /// The port answers the two halves of that whose numbers the map leaves trivial and refuses the
    /// rest:
    ///
    /// * the impact damage must be 0 - all 96 of the map's `AUin` rows set `Uin1` 0, so this is the
    ///   only shape the script has, and it keeps the port clear of guessing the ability's spell
    ///   damage typing;
    /// * the impact delay must be 0 (all 96 rows: `Uin3` 0), so the blast lands with the cast;
    /// * the stun lands on every **enemy** body inside the row's `aare` for `adur`, or `ahdu` on a
    ///   hero (the map's rows are 0.2..3.5 s, `ahdu` a tenth of it), as the same unnamed stun
    ///   [`BuffKind::Stun`] `Awfb` lands - the row's own `abuf` `BPSE` is *not* the stun buff (the
    ///   engine's shared `Bstu` is), so it is not claimed as one;
    /// * the summon is a unit type the port already admits as an inert dummy (`h0C5` in all 96 rows,
    ///   `uaen` 0, `uabi` `Aloc,Amrf,Avul`) with `Uin2` seconds of timed life (0.01 in all 96), so it
    ///   can neither act nor be acted on. A summon of a type with a weapon is unmodelled.
    pub(crate) fn inferno(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, level: i32, a: &[Value]) -> Result<Value, VmError> {
        let (x, y) = match (a.get(2), a.get(3)) {
            (Some(point), None) => st.location(point).ok_or_else(|| VmError::Unsupported(format!("{order} of a null location")))?,
            (Some(px), Some(py)) => (px.real(), py.real()),
            _ => return Err(VmError::Unsupported(format!("{order} without a point"))),
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        if lv.impact_delay > 0.0 {
            return Err(VmError::Unsupported(format!("{order} impact delay")));
        }
        if lv.data_a != 0.0 {
            return Err(VmError::Unsupported(format!("{order} impact damage")));
        }
        if lv.area <= 0.0 || lv.dur <= 0.0 {
            return Err(VmError::Unsupported(format!("{order} without an area or a stun")));
        }
        let Some(caster) = st.unit(caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let dist = ((caster.x - x).powi(2) + (caster.y - y).powi(2)).sqrt();
        let now = st.now;
        // FOUNDATION checkpoint 49: an out-of-range point is not a refused order in the engine.
        // A unit ordered to a point beyond its ability's cast range walks toward it and casts when
        // it is inside the range (Warsmash `CAbstractRangedBehavior.isWithinRange` compares
        // `unit.canReach(target, ability.getCastRange())` and `CBehaviorMoveIntoRangeFor` moves the
        // caster until that holds - `engine-external:cast-into-range`). The port charges the walk as
        // a straight line at the caster's own `umvs` and lands the payload at the arrival time; the
        // engine's own path search stays its residual, the same one every walked leg carries.
        let mut land = now;
        if dist > lv.range {
            if !self.caps.inferno_approach {
                return Err(VmError::Unsupported(format!("{order} out of range")));
            }
            // A row with no cast range at all (`aran` absent and no base row) is a range the port
            // would have to invent, so it keeps refusing rather than walking to an invented point.
            if lv.range <= 0.0 {
                return Err(VmError::Unsupported(format!("{order} out of range without a cast range")));
            }
            let Some(speed) = self.speeds.get(&caster.type_id).copied() else {
                return Err(VmError::Unsupported(format!("{order} out of range without a walk speed")));
            };
            // A caster that cannot move never arrives: the engine leaves the order standing and the
            // cast never happens. The map's own sites are exactly that shape - `h04V` (a `hhou`
            // child with no `umvs`, so the base building's 0) is the dummy the three handlers create
            // and the point they order is 10.6 units past the row's 9999 `aran`.
            if speed <= 0.0 {
                if let Some(u) = st.unit_mut(caster_v) {
                    u.order = order_id(order);
                }
                return Ok(Value::Bool(true));
            }
            let walk = f64::from(dist - lv.range) / f64::from(speed);
            // The caster's own `UnitApplyTimedLife` bounds the order: a dummy whose timed life ends
            // before it can arrive never casts, and the engine drops the order with it.
            if caster.timed_life.is_some_and(|life| walk > f64::from(life)) {
                if let Some(u) = st.unit_mut(caster_v) {
                    u.order = order_id(order);
                }
                return Ok(Value::Bool(true));
            }
            land += walk;
        }
        // The map's `atar` ("air,enemies,ground" on all 96 rows) goes through the same categorised
        // check a unit-target cast does: an ally, a structure or a dead body is not hit. The bodies
        // are taken at their positions **at the cast**: the engine's blast happens when the caster
        // finishes walking, and the port does not advance a script dummy's own position, so a body
        // that would have walked into or out of the radius within the delay is read where the sample
        // put it (the same presentation gap the carrion wave's flight time records).
        let mut hit: Vec<(Body, u64, f32)> = Vec::new();
        for w in self.units.iter() {
            if (w.x - x).powi(2) + (w.y - y).powi(2) > lv.area * lv.area {
                continue;
            }
            let ally = st.is_ally(caster.owner, w.owner);
            let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
            match targets_allow(&lv.targets, caster.owner, w, ally, life > 0.405) {
                Ok(true) => hit.push((w.body, w.key, if w.classes.contains("hero") { lv.hero_dur } else { lv.dur })),
                Ok(false) => {}
                Err(e) => return Err(VmError::Unsupported(e)),
            }
        }
        for (body, key, secs) in hit {
            if secs <= 0.0 {
                continue;
            }
            let buff = Buff { kind: BuffKind::Stun, level: level.max(1), from: land, until: land + f64::from(secs) };
            self.buff_set.entry(key).or_default().insert(0, Some(buff));
            self.effects.push(Effect::Buff { target: body, key, id: 0, buff });
        }
        if lv.summon != 0 {
            if !self.inert.contains(&lv.summon) {
                return Err(VmError::Unsupported(format!("{order} summons {}", rawcode(lv.summon))));
            }
            if lv.data_b <= 0.0 {
                return Err(VmError::Unsupported(format!("{order} summon without a timed life")));
            }
            st.new_unit(VmUnit { type_id: lv.summon, owner: caster.owner, x, y, facing: 0.0, timed_life: Some(lv.data_b), ..Default::default() });
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 35: an `AUcs` point cast (see [`CastKind::CarrionSwarm`]).
    ///
    /// FOUNDATION checkpoint 40: the wave is now modelled in full. `engine-external:carrion-wave`
    /// names every number: the channel runs from the caster toward the ordered point for `Ucs3`
    /// (`ABILITY_RLF_DISTANCE_UCS3`) game units, its radius growing from `aare` (the object editor's
    /// "area of effect", the width at the caster) to `Ucs4` (`ABILITY_RLF_FINAL_AREA_UCS4`, "the
    /// radius at the tail end of the spell" - Blizzard's own 2.0.3 patch note for the same
    /// widening-channel family), and every body inside it takes `Ucs1` (`ABILITY_RLF_DAMAGE_UCS1`)
    /// once, bounded by `Ucs2` (`ABILITY_RLF_MAX_DAMAGE_UCS2`) across the whole wave.
    ///
    /// The cast is still refused in the cases the port cannot state honestly: a wave with no
    /// distance or no radius (nothing to sweep), a channel whose `Ucs2` bound this wave would
    /// exceed (the arithmetic of a bound that bites is not registered - no map row's bound can), and
    /// a body whose targets-allowed class the port cannot read. A wave ordered onto the caster's own
    /// point runs along the caster's facing (the four sites that do it create the dummy with
    /// `GetUnitFacing(attacker)` for exactly that reason).
    ///
    /// Residuals: the wave's own flight time (the hits land with the cast, the same shape the
    /// bolt's damage takes) and the engine's per-tick sweep, so a body that walks into the corridor
    /// after the cast is not hit by the port.
    pub(crate) fn carrion_wave(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, level: i32, a: &[Value]) -> Result<Value, VmError> {
        let (x, y) = match (a.get(2), a.get(3)) {
            (Some(point), None) => st.location(point).ok_or_else(|| VmError::Unsupported(format!("{order} of a null location")))?,
            (Some(px), Some(py)) => (px.real(), py.real()),
            _ => return Err(VmError::Unsupported(format!("{order} without a point"))),
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        if lv.data_a != 0.0 && !self.caps.wave_damage {
            return Err(VmError::Unsupported(format!("{order} damage")));
        }
        let Some(caster) = st.unit(caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let dist = ((caster.x - x).powi(2) + (caster.y - y).powi(2)).sqrt();
        if dist > lv.range {
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        if lv.data_a != 0.0 {
            // The channel's own numbers. A row the map leaves alone carries the base's (800 out,
            // 300 at the tail), so 0 here means the table is missing rather than a zero-length
            // wave - refused instead of swept as a point.
            if lv.distance <= 0.0 || lv.area < 0.0 || lv.final_area < 0.0 {
                return Err(VmError::Unsupported(format!("{order} without a channel")));
            }
            let (dx, dy) = if dist > 1e-6 {
                (f64::from(x - caster.x) / f64::from(dist), f64::from(y - caster.y) / f64::from(dist))
            } else {
                // FOUNDATION checkpoint 40: a wave ordered onto the caster's **own** point. The
                // engine resolves that aim along the caster's facing (a mapper's own report: a
                // dummy ordered to `carrionswarm` after `SetUnitPosition` "always throws it the
                // current facing"), and the map relies on exactly that: four of its six sites
                // create the dummy with `GetUnitFacing(attacker)` and then order the wave at the
                // dummy's own location (`y0t` :77797-:77800). The facing the port answers is the
                // script's own write, so this is the map's number rather than a guess. Degrees,
                // 0 = +x, the same convention `BlzSetUnitFacingEx`/`GetUnitFacing` carry.
                let radians = f64::from(caster.facing).to_radians();
                (radians.cos(), radians.sin())
            };
            let len = f64::from(lv.distance);
            let (near, far) = (f64::from(lv.area), f64::from(lv.final_area));
            let mut hit: Vec<(Body, f32)> = Vec::new();
            for w in self.units.iter() {
                let px = f64::from(w.x) - f64::from(caster.x);
                let py = f64::from(w.y) - f64::from(caster.y);
                let along = px * dx + py * dy;
                if along < 0.0 || along > len {
                    continue;
                }
                // The corridor's radius at this station, and the body's distance off the axis.
                let radius = near + (far - near) * (along / len);
                let off = (px * px + py * py - along * along).max(0.0).sqrt();
                if off > radius {
                    continue;
                }
                let ally = st.is_ally(caster.owner, w.owner);
                let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
                match targets_allow(&lv.targets, caster.owner, w, ally, life > 0.405) {
                    Ok(true) => hit.push((w.body, lv.data_a)),
                    Ok(false) => {}
                    Err(e) => return Err(VmError::Unsupported(e)),
                }
            }
            if lv.max_damage > 0.0 {
                let total: f32 = hit.iter().map(|(_, amount)| *amount).sum();
                if total > lv.max_damage {
                    return Err(VmError::Unsupported(format!("{order} over its maximum damage")));
                }
            }
            let damage_type = spec.kind.ability_damage_type();
            for (body, amount) in hit {
                self.damage(body, amount, ATTACK_TYPE_SPELLS, damage_type);
            }
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 55: an `ANst` point cast ([`CastKind::Stampede`]) - the Beast Master's
    /// stampede, whose beasts are **projectiles**, not summoned bodies.
    ///
    /// The evidence (`engine-external:stampede`) states the lifecycle and, what matters here, the
    /// number: a lizard's collision deals `Nst3` ("damage per lizard") inside `Nst4`, and every one
    /// of the four `ANst` rows this map casts writes `Nst3` **0** - the cast is a spawn of
    /// presentation projectiles and no number. So a zero-damage row answers true and keeps the
    /// order, and a row that carries `Nst3` refuses: the port prices no beast's collision, and a 0
    /// radius (`Nst2`) would make its own sweep meaningless anyway.
    ///
    /// Residuals: the emission cadence and the spawn line's distribution are OpenRealm's own model
    /// (its page lists them as "not proven to be exact retail"), and no port body is a beast, so
    /// while `Nst3` is 0 neither is a number this port could carry.
    pub(crate) fn stampede(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, level: i32, a: &[Value]) -> Result<Value, VmError> {
        let (x, y) = match (a.get(2), a.get(3)) {
            (Some(point), None) => st.location(point).ok_or_else(|| VmError::Unsupported(format!("{order} of a null location")))?,
            (Some(px), Some(py)) => (px.real(), py.real()),
            _ => return Err(VmError::Unsupported(format!("{order} without a point"))),
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        if lv.data_a != 0.0 {
            return Err(VmError::Unsupported(format!("{order} damage")));
        }
        let Some(caster) = st.unit(caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let dist = ((caster.x - x).powi(2) + (caster.y - y).powi(2)).sqrt();
        if lv.range > 0.0 && dist > lv.range {
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 55: an `ANcs` point cast ([`CastKind::ClusterRockets`]).
    ///
    /// What the two sources state (`engine-external:cluster-rockets`): `Ncs1` is the damage **per
    /// damage interval**, `Ncs2` the interval, `Ncs4` the shared budget one interval may deal (the
    /// data is "scaled to this budget before integer distribution and capped after rounding", 0 =
    /// uncapped), `Ncs5` the structure **multiplier** and `Ncs6` the damage-sequence window; `Ncs3`
    /// is "the presentation-only number of rockets" which does **not** multiply the damage; and
    /// `BNcs` stuns the eligible **ground** victims of the first wave for `adur` (Warsmash's
    /// `doChannelTick` stuns on `currentWave == 1` and damages every later one).
    ///
    /// The port lands that as two channels: the stun as a [`BuffKind::Stun`] at the cast, and the
    /// damage as one [`Effect::Dot`] per body - `Ncs1` every `Ncs2` seconds for `Ncs6` seconds, the
    /// amount held to `Ncs4 / n` (the engine's own division when a wave would overspend) and a
    /// building multiplied by `Ncs5`. A structure whose factor is 0 takes nothing.
    ///
    /// Residuals: the rocket scatter and the launch frames (Warsmash's own constants), and the
    /// engine's integer distribution inside a wave - neither moves a number while one body takes
    /// `Ncs1` 10 against a 10 budget.
    pub(crate) fn cluster_rockets(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, level: i32, a: &[Value]) -> Result<Value, VmError> {
        let (x, y) = match (a.get(2), a.get(3)) {
            (Some(point), None) => st.location(point).ok_or_else(|| VmError::Unsupported(format!("{order} of a null location")))?,
            (Some(px), Some(py)) => (px.real(), py.real()),
            _ => return Err(VmError::Unsupported(format!("{order} without a point"))),
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        let Some(caster) = st.unit(caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let dist = ((caster.x - x).powi(2) + (caster.y - y).powi(2)).sqrt();
        if lv.range > 0.0 && dist > lv.range {
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        let now = st.now;
        let hit = self.area_bodies(st, caster.owner, x, y, lv.area, &lv.targets)?;
        let count = hit.len() as f32;
        let mut per = lv.data_a;
        if lv.max_wave_damage > 0.0 && per * count > lv.max_wave_damage && count > 0.0 {
            per = lv.max_wave_damage / count;
        }
        if per < 0.0 {
            return Err(VmError::Unsupported(format!("{order} with negative damage")));
        }
        if per > 0.0 && (lv.interval <= 0.0 || lv.sequence <= 0.0) {
            return Err(VmError::Unsupported(format!("{order} without an interval or a window")));
        }
        let damage_type = spec.kind.ability_damage_type();
        let mut land: Vec<(Body, u64, f32, bool, f32)> = Vec::new();
        for index in hit {
            let w = &self.units[index];
            // "air targets can take damage when allowed by `targs` but are **not** stunned": the
            // body's own `utar` words are the class the check reads.
            let air = w.classes.iter().any(|c| c.strip_prefix("targ:") == Some("air"));
            let building = w.classes.contains("structure");
            let amount = if building { per * lv.building_factor } else { per };
            let secs = if w.classes.contains("hero") { lv.hero_dur } else { lv.dur };
            land.push((w.body, w.key, amount, air, secs));
        }
        for (body, key, amount, air, secs) in land {
            if secs > 0.0 && !air {
                let buff = Buff { kind: BuffKind::Stun, level: level.max(1), from: now, until: now + f64::from(secs) };
                self.buff_set.entry(key).or_default().insert(lv.buff, Some(buff));
                self.effects.push(Effect::Buff { target: body, key, id: lv.buff, buff });
            }
            if amount > 0.0 {
                self.effects.push(Effect::Dot {
                    target: body,
                    key,
                    from: now,
                    until: now + f64::from(lv.sequence),
                    interval: f64::from(lv.interval),
                    amount,
                    attack: ATTACK_TYPE_SPELLS,
                    damage: damage_type,
                });
            }
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 55: an `ANsi` point cast ([`CastKind::Silence`]).
    ///
    /// The field is a **flag set**, not a boolean: `Nsi1` is typed `silenceFlags` in Tasyen's field
    /// test and `ABILITY_ILF_ATTACKS_PREVENTED` in the vendored JASS hints, and the stock row's 8 is
    /// the word for "spells" (the inference `engine-external:silence-flags` records). `Nsi3`/`Nsi4`
    /// are **signed fractions** - "At any value over 0.0 the speed increases by that amount" - so the
    /// map's `A0YU` (`Nsi1` 0, `Nsi3` 0.2, `adur` 3.25) blocks no channel and gives the bodies its
    /// base `targs1` allows a fifth more movement for 3.25 s.
    ///
    /// The port prices the fractions and refuses a row that writes `Nsi1`: its lane rows cast
    /// nothing, so a channel block would be an effect with no body to land on, and answering true
    /// would drop it silently. It also refuses a non-zero `Nsi2` (a miss chance no port body rolls).
    ///
    /// Residuals: the flag word's other bit values (only 0 and 8 are observed), and whether a
    /// positive `Nsi3` on a lane row should also scale the port's own track slide - the engine
    /// states the fraction, not which of the port's movement models it lands on; the lane walk is
    /// the one number a lane row moves by, so that is where it lands.
    pub(crate) fn silence(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, level: i32, a: &[Value]) -> Result<Value, VmError> {
        let (x, y) = match (a.get(2), a.get(3)) {
            (Some(point), None) => st.location(point).ok_or_else(|| VmError::Unsupported(format!("{order} of a null location")))?,
            (Some(px), Some(py)) => (px.real(), py.real()),
            _ => return Err(VmError::Unsupported(format!("{order} without a point"))),
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        if lv.data_a != 0.0 {
            return Err(VmError::Unsupported(format!("{order} flags")));
        }
        let Some(caster) = st.unit(caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let dist = ((caster.x - x).powi(2) + (caster.y - y).powi(2)).sqrt();
        if lv.range > 0.0 && dist > lv.range {
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        let now = st.now;
        let hit = self.area_bodies(st, caster.owner, x, y, lv.area, &lv.targets)?;
        let mut land: Vec<(Body, u64, f64)> = Vec::new();
        for index in hit {
            let w = &self.units[index];
            let secs = if w.classes.contains("hero") { lv.hero_dur } else { lv.dur };
            if secs <= 0.0 {
                return Err(VmError::Unsupported(format!("{order} with duration {secs}")));
            }
            land.push((w.body, w.key, f64::from(secs)));
        }
        for (body, key, secs) in land {
            let buff = Buff { kind: BuffKind::Speed { move_speed: lv.move_speed_delta, attack_speed: lv.attack_speed_delta }, level: level.max(1), from: now, until: now + secs };
            self.buff_set.entry(key).or_default().insert(lv.buff, Some(buff));
            self.effects.push(Effect::Buff { target: body, key, id: lv.buff, buff });
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 55: an `AHbz` point cast whose waves **carry damage**
    /// ([`CastKind::Blizzard`], `engine-external:blizzard-waves`).
    ///
    /// ScrewTheTrees' retail test states every term: the inter-wave interval is the ability's own
    /// cast time (`acas`, "Value - Cast Time is the interval between waves", and Warsmash's
    /// `waveDelay = getCastingTime(); setCastingTime(0)`), `Hbz2` is one wave's damage ("Deals magical
    /// spell-damage"), `Hbz6` a wave's cap (0 = unlimited, and "Damage will be split equally to all
    /// affected targets"), and `Hbz4` a **multiplier** on a building ("Setting it to 0 -> No damage to
    /// buildings"). `targs1` is `_` on the base row, which the port already reads as "every type and
    /// every relation" (`targets_allow_parts` skips an empty word and falls back to the category
    /// defaults), and the map's `A03N` writes no `atar` - so a wave hits every body in `aare`.
    ///
    /// The port lands one [`Effect::Dot`] per body: `Hbz2` every `acas` for `Hbz1` waves, the amount
    /// held to `Hbz6 / n` when a wave would overspend, a building multiplied by `Hbz4` (0 = nothing).
    ///
    /// Residual: the engine's own ~0.9 s shard-fall delay before a wave lands, which ScrewTheTrees
    /// states as an observation rather than a field - the port lands the waves on its clock and
    /// records the delay, the way it does for the chain's jump spacing.
    pub(crate) fn blizzard(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, lv: &CastLevel, a: &[Value]) -> Result<Value, VmError> {
        let (x, y) = match (a.get(2), a.get(3)) {
            (Some(point), None) => st.location(point).ok_or_else(|| VmError::Unsupported(format!("{order} of a null location")))?,
            (Some(px), Some(py)) => (px.real(), py.real()),
            _ => return Err(VmError::Unsupported(format!("{order} without a point"))),
        };
        if lv.wave_dot != 0.0 {
            // `Hbz5` ("Damage a second") is a buff-borne DoT whose tick field the port has no reading
            // for beyond the first hit; the two cast rows write it 0, so a row that carries one
            // refuses rather than dropping it.
            return Err(VmError::Unsupported(format!("{order} damage over time")));
        }
        let Some(caster) = st.unit(caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let dist = ((caster.x - x).powi(2) + (caster.y - y).powi(2)).sqrt();
        if lv.range > 0.0 && dist > lv.range {
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        if lv.waves < 1.0 || lv.interval <= 0.0 {
            return Err(VmError::Unsupported(format!("{order} without waves or an interval")));
        }
        let now = st.now;
        let hit = self.area_bodies(st, caster.owner, x, y, lv.area, &lv.targets)?;
        let count = hit.len() as f32;
        let mut per = lv.wave_damage;
        if lv.max_wave_damage > 0.0 && per * count > lv.max_wave_damage && count > 0.0 {
            per = lv.max_wave_damage / count;
        }
        let damage_type = spec.kind.ability_damage_type();
        let mut land: Vec<(Body, u64, f32)> = Vec::new();
        for index in hit {
            let w = &self.units[index];
            // Checkpoint 56/58: an army body carries a pool (its type's `uhpm`, plus the hero
            // model's STR terms on a hero), so a wave's damage lands on it through the same
            // `Effect::Damage`/`Effect::Dot` arms every other body takes. Only a body whose pool the
            // presentation cannot state (`life_known` false: a type with no `uhpm` row) keeps the
            // counted `dropped_army_hits` residual, and that count is made in `damage()` when the
            // wave lands rather than here.
            let amount = if w.classes.contains("structure") { per * lv.building_factor } else { per };
            land.push((w.body, w.key, amount));
        }
        for (body, key, amount) in land {
            if amount <= 0.0 {
                continue;
            }
            self.effects.push(Effect::Dot {
                target: body,
                key,
                from: now,
                until: now + f64::from(lv.interval) * f64::from(lv.waves),
                interval: f64::from(lv.interval),
                amount,
                attack: ATTACK_TYPE_SPELLS,
                damage: damage_type,
            });
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 55: an `ANfl`/`ACfl` cast ([`CastKind::ForkedLightning`]).
    ///
    /// The order names a **unit**, but the payload is the wave `AUcs` already models: OpenWarcraft3's
    /// "Travelling Carrion Swarm and Crushing Wave" page states the geometry for the field positions
    /// the two bases share ("The clicked point determines direction only ... `DataC` determines the
    /// travelled distance, `Area` the initial half-width, `DataD` the final half-width ... Targets
    /// already hit are remembered ... and cannot be hit again"). `ANfl` puts `Ocl2` - a **target
    /// count** - where `AUcs` puts its damage cap, so the port stops after `Ocl2` bodies and never
    /// reads a total (the reading `engine-external:forked-lightning` names as the one the old wall
    /// got wrong).
    ///
    /// The map orders it at the body it struck (`IssueTargetOrder(Pdt,"forkedlightning",hdt)`), so
    /// the wave runs from the caster toward **that body's point**; a body beyond `Ucs3` is not hit
    /// (the corridor's own length), which is why the two map rows write 1,700 for a target up to
    /// 1,750 away.
    ///
    /// Residuals: which bodies the count leaves out when more are inside the corridor (the engine's
    /// group order, the same residual `Efk3` carries - the port takes them in world order) and the
    /// wave's travel time (the hits land with the cast, as the carrion wave's do).
    pub(crate) fn forked_lightning(&mut self, st: &mut VmState, caster_v: &Value, caster: &VmUnit, order: &str, spec: &CastSpec, lv: &CastLevel, w: &WorldUnit) -> Result<Value, VmError> {
        if lv.max_targets < 1.0 {
            return Err(VmError::Unsupported(format!("{order} without a target count")));
        }
        if lv.distance <= 0.0 || lv.area < 0.0 || lv.final_area < 0.0 {
            return Err(VmError::Unsupported(format!("{order} without a channel")));
        }
        let dx0 = f64::from(w.x) - f64::from(caster.x);
        let dy0 = f64::from(w.y) - f64::from(caster.y);
        let aim = (dx0 * dx0 + dy0 * dy0).sqrt();
        let (dx, dy) = if aim > 1e-6 {
            (dx0 / aim, dy0 / aim)
        } else {
            // A wave aimed at the caster's own point runs along its facing, the rule the carrion
            // wave's own-point arm already records.
            let radians = f64::from(caster.facing).to_radians();
            (radians.cos(), radians.sin())
        };
        let len = f64::from(lv.distance);
        let (near, far) = (f64::from(lv.area), f64::from(lv.final_area));
        let mut hit: Vec<(Body, f32)> = Vec::new();
        for other in self.units.iter() {
            let px = f64::from(other.x) - f64::from(caster.x);
            let py = f64::from(other.y) - f64::from(caster.y);
            let along = px * dx + py * dy;
            if along < 0.0 || along > len {
                continue;
            }
            let radius = near + (far - near) * (along / len);
            let off = (px * px + py * py - along * along).max(0.0).sqrt();
            if off > radius {
                continue;
            }
            let ally = st.is_ally(caster.owner, other.owner);
            let life = self.life_set.get(&other.key).copied().unwrap_or(other.life);
            match targets_allow(&lv.targets, caster.owner, other, ally, life > 0.405) {
                Ok(true) => hit.push((other.body, lv.data_a)),
                Ok(false) => {}
                Err(e) => return Err(VmError::Unsupported(e)),
            }
        }
        hit.truncate(lv.max_targets as usize);
        let damage_type = spec.kind.ability_damage_type();
        for (body, amount) in hit {
            if amount > 0.0 {
                self.damage(body, amount, ATTACK_TYPE_SPELLS, damage_type);
            }
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 45: one **immediate** cast's payload - the area around the caster.
    ///
    /// * [`CastKind::FanOfKnives`]: `Efk1` damage to every body the row's `atar` allows inside
    ///   `aare`, at most `Efk3` of them, with the whole cast bounded by `Efk2`. The engine's
    ///   `Enhanced` damage type takes the defence-type multiplier and no armour
    ///   (`engine-external:fan-of-knives`). Which bodies the bound leaves out when more are in range
    ///   than `Efk3` is the engine's own group order, which no registered source states - the port
    ///   takes them in the world's order (the army body, then the lane line, then the stage), the
    ///   same reading the `A11Y` blast records for its targets, and records it as a residual.
    /// * [`CastKind::HowlOfTerror`]/[`CastKind::Roar`]: `Roa1` as a [`BuffKind::Damage`] fraction on
    ///   every body `atar` allows inside `aare`, for `adur` (`ahdu` on a hero). No damage of its own.
    pub(crate) fn radial(&mut self, st: &mut VmState, caster_v: &Value, caster: &VmUnit, order: &str, spec: &CastSpec, level: i32) -> Result<Value, VmError> {
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        let now = st.now;
        match spec.kind {
            CastKind::FanOfKnives => {
                if lv.area <= 0.0 {
                    // A row with no radius covers nothing: the order is still a cast the engine
                    // accepts, and no number moves.
                    if let Some(u) = st.unit_mut(caster_v) {
                        u.order = order_id(order);
                    }
                    return Ok(Value::Bool(true));
                }
                if lv.max_targets < 1.0 {
                    return Err(VmError::Unsupported(format!("{order} without a target bound")));
                }
                let mut hit = self.area_bodies(st, caster.owner, caster.x, caster.y, lv.area, &lv.targets)?;
                if (hit.len() as f32) > lv.max_targets {
                    hit.truncate(lv.max_targets as usize);
                }
                if lv.max_total > 0.0 && lv.data_a * hit.len() as f32 > lv.max_total {
                    return Err(VmError::Unsupported(format!("{order} over its maximum total damage")));
                }
                let damage_type = spec.kind.ability_damage_type();
                for index in hit {
                    let body = self.units[index].body;
                    self.damage(body, lv.data_a, ATTACK_TYPE_SPELLS, damage_type);
                }
            }
            CastKind::HowlOfTerror | CastKind::Roar => {
                if lv.area <= 0.0 || lv.dur <= 0.0 {
                    return Err(VmError::Unsupported(format!("{order} without an area or a duration")));
                }
                let hit = self.area_bodies(st, caster.owner, caster.x, caster.y, lv.area, &lv.targets)?;
                let mut land: Vec<(Body, u64, f64)> = Vec::new();
                for index in hit {
                    let w = &self.units[index];
                    let secs = if w.classes.contains("hero") { lv.hero_dur } else { lv.dur };
                    if secs <= 0.0 {
                        continue;
                    }
                    land.push((w.body, w.key, f64::from(secs)));
                }
                for (body, key, secs) in land {
                    let buff = Buff { kind: BuffKind::Damage { fraction: lv.damage_fraction }, level: level.max(1), from: now, until: now + secs };
                    self.buff_set.entry(key).or_default().insert(lv.buff, Some(buff));
                    self.effects.push(Effect::Buff { target: body, key, id: lv.buff, buff });
                }
            }
            // FOUNDATION checkpoint 55: `battleroar` - `Nbr1` as a **flat** attack-damage increase on
            // the bodies the row's `atar` allows inside `aare` for `adur`/`ahdu`. The map's `A0SL`
            // is `Nbr1` 70,000 in 99,999 on `atar` `invulnerable,sapper,ground,player`, i.e. the
            // caster's own army - which is exactly the body whose attack the port computes.
            CastKind::BattleRoar => {
                if lv.area <= 0.0 || lv.dur <= 0.0 {
                    return Err(VmError::Unsupported(format!("{order} without an area or a duration")));
                }
                let hit = self.area_bodies(st, caster.owner, caster.x, caster.y, lv.area, &lv.targets)?;
                let mut land: Vec<(Body, u64, f64)> = Vec::new();
                for index in hit {
                    let w = &self.units[index];
                    let secs = if w.classes.contains("hero") { lv.hero_dur } else { lv.dur };
                    if secs <= 0.0 {
                        continue;
                    }
                    land.push((w.body, w.key, f64::from(secs)));
                }
                for (body, key, secs) in land {
                    let buff = Buff { kind: BuffKind::FlatDamage { amount: lv.data_a }, level: level.max(1), from: now, until: now + secs };
                    self.buff_set.entry(key).or_default().insert(lv.buff, Some(buff));
                    self.effects.push(Effect::Buff { target: body, key, id: lv.buff, buff });
                }
            }
            _ => return Err(VmError::Unsupported(format!("{order} is not an immediate cast"))),
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 48: `Asds`'s self-destruct (`engine-external:self-destruct`).
    ///
    /// Warsmash `CAbilityKaboom`: `doEffect` kills the caster, and on its death the blast enumerates
    /// every body within `max(partialRadius, fullRadius)` of the caster's own point. A body inside
    /// `fullRadius` takes `Dda2`, one outside it (but inside the partial radius) takes `Dda4`, and a
    /// building's share is multiplied by `Sds1`. The damage is `CAttackType.SPELLS` (the JASS
    /// `ATTACK_TYPE_NORMAL`, [`ATTACK_TYPE_SPELLS`]) with `CDamageType.DEMOLITION`
    /// ([`DAMAGE_TYPE_DEMOLITION`]), so the port's `spell_damage` applies the defence-type multiplier
    /// and no armour.
    ///
    /// The map's `A03A` writes `Dda1` 500, `Dda2` 10000, `Dda3`/`Dda4` 0 and `Sds1` 1, so every
    /// enemy body within 500 of the caster takes 10,000. What the port does not claim: the engine's
    /// cast-range check (`CAbilityKaboom.populateData` adds 128 to the base row's range, which this
    /// tree does not hold), the body's `canReach` collision term (the port measures point distance,
    /// the reading every other area cast records). A hit on an **army** body is priced (checkpoint
    /// 56's `uhpm` pool, checkpoint 58's hero half), so it lands like any other.
    pub(crate) fn self_destruct(&mut self, st: &mut VmState, caster_v: &Value, caster: &VmUnit, order: &str, spec: &CastSpec, level: i32) -> Result<Value, VmError> {
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.full_radius <= 0.0 && lv.partial_radius <= 0.0 {
            return Err(VmError::Unsupported(format!("{order} without a blast radius")));
        }
        let radius = lv.full_radius.max(lv.partial_radius);
        let hit = self.area_bodies(st, caster.owner, caster.x, caster.y, radius, &lv.targets)?;
        let damage_type = spec.kind.ability_damage_type();
        let mut land: Vec<(Body, f32)> = Vec::new();
        for index in hit {
            let w = &self.units[index];
            let dx = f64::from(w.x) - f64::from(caster.x);
            let dy = f64::from(w.y) - f64::from(caster.y);
            let dist = (dx * dx + dy * dy).sqrt();
            let amount = if dist <= f64::from(lv.full_radius) { lv.data_a } else { lv.partial_damage };
            if amount == 0.0 {
                continue;
            }
            let building = w.classes.contains("structure");
            if building && lv.building_factor == 0.0 {
                return Err(VmError::Unsupported(format!("{order} on a building with no damage factor")));
            }
            let amount = if building { amount * lv.building_factor } else { amount };
            land.push((w.body, amount));
        }
        for (body, amount) in land {
            self.damage(body, amount, ATTACK_TYPE_SPELLS, damage_type);
        }
        // `doEffect` kills the caster (common.j :16810's kill: life 0, no killer, no bounty).
        if let Some(u) = st.unit_mut(caster_v) {
            u.dead = true;
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 45: the bodies an area cast may hit, in the world's own order (the
    /// army bodies, then the lane line, then the stage), filtered by the row's `atar`.
    fn area_bodies(&self, st: &VmState, caster_owner: i32, x: f32, y: f32, radius: f32, targets: &[String]) -> Result<Vec<usize>, VmError> {
        let mut hit = Vec::new();
        for (index, w) in self.units.iter().enumerate() {
            let dx = f64::from(w.x) - f64::from(x);
            let dy = f64::from(w.y) - f64::from(y);
            if dx * dx + dy * dy > f64::from(radius) * f64::from(radius) {
                continue;
            }
            let ally = st.is_ally(caster_owner, w.owner);
            let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
            match targets_allow(targets, caster_owner, w, ally, life > 0.405) {
                Ok(true) => hit.push(index),
                Ok(false) => {}
                Err(e) => return Err(VmError::Unsupported(e)),
            }
        }
        Ok(hit)
    }

    /// FOUNDATION checkpoint 45: `AOcl`'s chain (`engine-external:chain-lightning`).
    ///
    /// The first body takes `Ocl1`; each jump then takes the previous jump's damage times
    /// `1 - Ocl3`, to a body the row's `atar` allows inside `aare` of the one it last hit and that
    /// the chain has not hit yet, until `Ocl2` bodies have been hit. The engine picks that body at
    /// random among the candidates (Warsmash `CAbilityChainLightning`: `possibleJumpTargets.get(
    /// getSeededRandom().nextInt(possibleJumpTargets.size()))`), so the port draws from the episode's
    /// own stream.
    ///
    /// Residuals: the engine spaces the jumps by a hardcoded 0.25 s (Warsmash's
    /// `SECONDS_BETWEEN_JUMPS`) and the port lands them with the cast - the same reading the carrion
    /// wave's flight and the bolt's travel take - and the map's damage is far above every lane body's
    /// own life, so a body dying between two jumps cannot change which bodies the chain covers.
    pub(crate) fn chain_lightning(&mut self, st: &mut VmState, caster_v: &Value, caster: &VmUnit, order: &str, spec: &CastSpec, lv: &CastLevel, first: WorldUnit) -> Result<Value, VmError> {
        if lv.jumps < 1.0 {
            return Err(VmError::Unsupported(format!("{order} without a target count")));
        }
        let damage_type = spec.kind.ability_damage_type();
        let mut damage = lv.data_a;
        let mut hit: Vec<u64> = vec![first.key];
        let mut current = first.clone();
        self.damage(first.body, damage, ATTACK_TYPE_SPELLS, damage_type);
        let multiplier = 1.0 - lv.jump_reduction;
        let mut remaining = lv.jumps as i32 - 1;
        while remaining > 0 {
            let mut candidates: Vec<usize> = Vec::new();
            for (index, w) in self.units.iter().enumerate() {
                if hit.contains(&w.key) {
                    continue;
                }
                let dx = f64::from(w.x) - f64::from(current.x);
                let dy = f64::from(w.y) - f64::from(current.y);
                if dx * dx + dy * dy > f64::from(lv.area) * f64::from(lv.area) {
                    continue;
                }
                let ally = st.is_ally(caster.owner, w.owner);
                let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
                match targets_allow(&lv.targets, caster.owner, w, ally, life > 0.405) {
                    Ok(true) => candidates.push(index),
                    Ok(false) => {}
                    Err(e) => return Err(VmError::Unsupported(e)),
                }
            }
            if candidates.is_empty() {
                break;
            }
            let draw = (self.rng)();
            let pick = candidates[((draw * candidates.len() as f64) as usize).min(candidates.len() - 1)];
            let next = self.units[pick].clone();
            damage *= multiplier;
            hit.push(next.key);
            self.damage(next.body, damage, ATTACK_TYPE_SPELLS, damage_type);
            current = next;
            remaining -= 1;
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 45: `ANab`'s acid cast (`engine-external:acid-bomb`).
    ///
    /// One target, three numbers: `Nab4` at the cast, an armour penalty of `Nab3` for `adur`
    /// (`ahdu` on a hero), and `Nab5` every `Nab6` seconds for the same `adur`. The tick count is
    /// `R2I(adur / Nab6)` - the reading [`crate::traits::A0s7Dot::tick_count`] already takes for the
    /// same ability's `A0S7` row - so a 2.7 s DoT at 0.27 s intervals lands ten ticks.
    pub(crate) fn acid_bomb(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, lv: &CastLevel, w: &WorldUnit, hero: bool) -> Result<Value, VmError> {
        let now = st.now;
        let dur = if hero { lv.hero_dur } else { lv.dur };
        let damage_type = spec.kind.ability_damage_type();
        if lv.data_a > 0.0 {
            self.damage(w.body, lv.data_a, ATTACK_TYPE_SPELLS, damage_type);
        }
        if lv.armor_cut > 0.0 && dur > 0.0 {
            let buff = Buff { kind: BuffKind::Armor { delta: -lv.armor_cut }, level: 1, from: now, until: now + f64::from(dur) };
            self.buff_set.entry(w.key).or_default().insert(lv.buff, Some(buff));
            self.effects.push(Effect::Buff { target: w.body, key: w.key, id: lv.buff, buff });
        }
        if lv.tick > 0.0 && lv.tick_interval > 0.0 && dur > 0.0 {
            let ticks = (f64::from(dur) / f64::from(lv.tick_interval)).round() as i64;
            if ticks > 0 {
                self.effects.push(Effect::Dot {
                    target: w.body,
                    key: w.key,
                    from: now,
                    until: now + f64::from(dur),
                    interval: f64::from(lv.tick_interval),
                    amount: lv.tick,
                    attack: ATTACK_TYPE_SPELLS,
                    damage: damage_type,
                });
            }
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 45: `Afae`'s armour cut (`engine-external:faerie-fire`). The whole
    /// payload is `Fae1` armour removed for `adur` (`ahdu` on a hero); no damage.
    pub(crate) fn faerie_fire(&mut self, st: &mut VmState, caster_v: &Value, _caster: &VmUnit, order: &str, lv: &CastLevel, w: &WorldUnit, hero: bool) -> Result<Value, VmError> {
        let now = st.now;
        let dur = if hero { lv.hero_dur } else { lv.dur };
        if lv.armor_cut <= 0.0 || dur <= 0.0 {
            return Err(VmError::Unsupported(format!("{order} without an armour cut or a duration")));
        }
        let buff = Buff { kind: BuffKind::Armor { delta: -lv.armor_cut }, level: 1, from: now, until: now + f64::from(dur) };
        self.buff_set.entry(w.key).or_default().insert(lv.buff, Some(buff));
        self.effects.push(Effect::Buff { target: w.body, key: w.key, id: lv.buff, buff });
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    pub(crate) fn damage(&mut self, target: Body, amount: f32, attack: i32, damage: i32) {
        // Warcraft 3 engine rule: an invulnerable unit (`Avul` -> `classes.contains("invulnerable")`)
        // cannot be damaged by `UnitDamageTarget`, `UnitDamagePoint`, or spell effects — only
        // explicit `KillUnit` / `SetUnitState` can affect it. All 441 player army/hero towers in
        // ORDR carry `Avul` with `uhpm = 10`, so omitting this check caused player AoE spells
        // (`UnitDamagePointLoc`, 198 call sites) to permanently kill the player's entire army.
        if self
            .units
            .iter()
            .any(|u| u.body == target && u.classes.contains("invulnerable"))
        {
            return;
        }
        match target {
            // Checkpoint 56: a non-hero army body's pool is map data (`uhpm`), so a script hit on it
            // lands as `Effect::Damage` and the episode reduces the pool (and drops the unit at 0).
            // Checkpoint 58: a **hero** body's pool is the same row plus the hero model's STR terms
            // (`MapData::spell_life_hero`), so it lands too. A body whose pool the presentation
            // cannot state (a type with no `uhpm` row) keeps the counted residual instead of being
            // hit for zero.
            Body::Army(_) if self.units.iter().any(|u| u.body == target && u.life_known) => {
                self.effects.push(Effect::Damage { target, amount, attack, damage })
            }
            Body::Army(_) => self.dropped_army_hits += 1,
            _ => self.effects.push(Effect::Damage { target, amount, attack, damage }),
        }
    }
}

impl Host for WorldHost<'_> {
    fn native(&mut self, ex: &mut Exec, st: &mut VmState, name: &str, a: &[Value]) -> Result<Value, VmError> {
        let n = |i: usize| a.get(i).map(Value::int).unwrap_or(0);
        let r = |i: usize| a.get(i).map(Value::real).unwrap_or(0.0);
        let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
        Ok(match name {
            // `Mto`/`yto` (`:4115`, `:4474`) seed the map's `OI` with `GetRandomInt(1,1000000)` when it
            // is 0. That is a live path, not a modelling error: the map's LCG
            // (`OI = ModuloInteger(0x10dcd*OI+1, 0x7fffffff)`) has exactly one zero preimage, so a
            // draw can land on OI == 0 and the next draw reseeds from the engine. The integer stream
            // is drawn from the episode's engine rng, the same engine-approx `GetRandomReal` below
            // carries (the identity of the stream is not verified). Only the map's seed moves; every
            // later draw is the map's own arithmetic on `OI`.
            "GetRandomInt" => {
                let (lo, hi) = (n(0), n(1));
                if hi < lo {
                    return Err(VmError::Unsupported(format!("GetRandomInt({lo},{hi})")));
                }
                let span = f64::from(hi - lo) + 1.0;
                Value::Int(lo.saturating_add(((self.rng)() * span) as i32))
            }
            // common.j `GetRandomReal`: the engine's random generator, not the map's `OI` stream.
            "GetRandomReal" => {
                let (lo, hi) = (r(0), r(1));
                Value::Real(lo + (hi - lo) * (self.rng)() as f32)
            }
            "GroupEnumUnitsInRange" | "GroupEnumUnitsInRangeOfLoc" | "GroupEnumUnitsInRect" | "GroupEnumUnitsOfPlayer" => {
                let (filter, pick): (Value, Box<dyn Fn(&WorldUnit) -> bool>) = match name {
                    "GroupEnumUnitsInRange" => {
                        let (x, y, rad) = (r(1), r(2), r(3));
                        (arg(4), Box::new(move |u: &WorldUnit| ((u.x - x).powi(2) + (u.y - y).powi(2)).sqrt() <= rad))
                    }
                    "GroupEnumUnitsInRangeOfLoc" => {
                        let (x, y) = st.location(&arg(1)).ok_or_else(|| st.rt("GroupEnumUnitsInRangeOfLoc without a location"))?;
                        let rad = r(2);
                        (arg(3), Box::new(move |u: &WorldUnit| ((u.x - x).powi(2) + (u.y - y).powi(2)).sqrt() <= rad))
                    }
                    "GroupEnumUnitsInRect" => {
                        let Some(HandleObj::Rect(x0, y0, x1, y1)) = arg(1).handle().and_then(|h| st.handles.get(h as usize)).cloned() else {
                            return Err(st.rt("GroupEnumUnitsInRect without a rect"));
                        };
                        (arg(2), Box::new(move |u: &WorldUnit| u.x >= x0 && u.x <= x1 && u.y >= y0 && u.y <= y1))
                    }
                    _ => {
                        let p = st.player_index(&arg(1)).unwrap_or(-99);
                        (arg(2), Box::new(move |u: &WorldUnit| u.owner == p))
                    }
                };
                // Candidates are the simulated bodies (army, lane, stage) in world order; the
                // script's dummies carry `Aloc`: "locust units ... cannot be spatially enumerated"
                // (common.j :13170/:13241). The origin-in-circle test is the engine's ("The
                // collision size of the unit does not matter"). Residuals: jassdoc documents a
                // 256x256-sector filter order the port does not follow, and that corpses are
                // included (the port removes dead bodies, so none is offered).
                let keys: Vec<u64> = self.units.iter().filter(|u| pick(u)).map(|u| u.key).collect();
                let cands: Vec<u32> = keys.iter().filter_map(|k| st.host_units.get(k).copied()).collect();
                ex.group_enum(self, st, &arg(0), cands, &filter)?;
                Value::Null
            }
            // FOUNDATION checkpoint 33: `GetUnitLoc(null)` answers a null location, the engine
            // behaviour Hive 274152 names ("null ... will be returned by many natives when a
            // reasonable location is not possible (eg the position of a null unit)"). The map's
            // machine stores hit it whenever a slot's unit handle was never saved
            // (`LoadUnitHandle(KR,0,as*500)`), and the location is then read as the origin by
            // `GetLocationX`/`GetLocationY`. `GetUnitX/Y/Facing` keep refusing a null unit: the
            // citation covers the location, not the coordinate readers.
            "GetUnitLoc" => match st.unit(&arg(0)) {
                Some(u) => Value::Handle(st.alloc(HandleObj::Location(u.x, u.y))),
                None if matches!(arg(0), Value::Null) => Value::Null,
                None => return Err(st.rt("unit read of a non-unit")),
            },
            "GetUnitX" => Value::Real(self.xy(st, &arg(0))?.0),
            "GetUnitY" => Value::Real(self.xy(st, &arg(0))?.1),
            "GetUnitFacing" => Value::Real(self.xy(st, &arg(0))?.2),
            "GetOwningPlayer" => match st.unit(&arg(0)) {
                Some(u) => st.player(u.owner),
                None => Value::Null,
            },
            "GetUnitTypeId" => Value::Int(st.unit(&arg(0)).map(|u| u.type_id).unwrap_or(0)),
            "SetUnitFacing" | "SetUnitFacingTimed" | "BlzSetUnitFacingEx"
                if self.caps.unit_position && (name != "BlzSetUnitFacingEx" || self.caps.facing_ex) =>
            {
                let target = arg(0);
                match st.unit(&target).map(|u| u.host_key) {
                    // FOUNDATION checkpoint 30: a **script dummy's** facing is the VM's own value, the
                    // same split checkpoint 23 made for a dummy's fly height; `GetUnitFacing` of such a
                    // dummy already answers it. A world body's facing is the episode's geometry
                    // (`spell_world` facing the attacker at its target), so a script write to it would
                    // fight the model and stays unmodelled. The `duration` argument is a turn
                    // interpolation the port does not animate: the write lands at once.
                    // FOUNDATION checkpoint 36 carries a world body's write the way checkpoint 28
                    // carried its prop window: the body keeps facing what the script set (`Caps::body_facing`,
                    // `Effect::Facing`), and the episode presents that value to the next dispatch. The
                    // map's two sites (`LWo` :19335's timer and `lgt` :58959) turn the body toward a
                    // spell's own direction while the animation runs; nothing here re-aims the lane.
                    Some(Some(key)) if self.caps.body_facing => {
                        let facing = r(1);
                        self.facing_set.insert(key, facing);
                        for u in self.units.iter() {
                            if u.key == key {
                                self.effects.push(Effect::Facing { target: u.body, key, value: facing });
                                break;
                            }
                        }
                        return Ok(Value::Null);
                    }
                    Some(Some(_)) => return Err(VmError::Unsupported(format!("{name} of a world unit"))),
                    Some(None) => {
                        if self.caps.facing {
                            let facing = r(1);
                            if let Some(u) = st.unit_mut(&target) {
                                u.facing = facing;
                            }
                        } else {
                            return Err(VmError::Unsupported(name.to_owned()));
                        }
                    }
                    None => {}
                }
                Value::Null
            }
            "GetUnitAbilityLevel" => Value::Int(st.unit(&arg(0)).and_then(|u| u.abilities.get(&n(1)).copied()).unwrap_or(0)),
            // FOUNDATION checkpoint 37: `SetUnitLookAt` (common.j :17447) aims a bone of the unit at a
            // target (`whichBone`, `lookAtTarget`, an offset); common.j's own note is that the result
            // follows "animation speed and blend time", and the script holds no reader of it, so the
            // call is accepted and stores nothing - no `Effect`, no per-unit field, the shape
            // checkpoint 36's `ShowUnit` took. A null unit is the no-op the same arm takes.
            "SetUnitLookAt" | "ResetUnitLookAt" if self.caps.unit_look => {
                if st.unit(&arg(0)).is_none() && !matches!(arg(0), Value::Null) {
                    return Err(st.rt("unit read of a non-unit"));
                }
                Value::Null
            }
            "UnitAddAbility" | "SetUnitAbilityLevel" => {
                let (ability, unit) = (n(1), arg(0));
                let Some(u) = st.unit(&unit) else { return Ok(Value::Bool(false)) };
                let have = u.abilities.get(&ability).copied().unwrap_or(0);
                let host = u.host_key.is_some();
                // FOUNDATION checkpoint 17: a dummy may hold the castable bases (`CastKind`); any
                // other ability on a dummy, and any non-`A04M` ability on a world unit, is not
                // modelled.
                // FOUNDATION checkpoint 47: the two cast bases this checkpoint prices are admitted
                // only under their own field, so the older configuration keeps refusing the write
                // exactly where it refused it before.
                let castable = !host
                    && self.casts.get(&ability).is_some_and(|spec| match spec.kind {
                        CastKind::Sleep => self.caps.sleep,
                        CastKind::Banish => self.caps.banish,
                        _ => true,
                    });
                // FOUNDATION checkpoint 24: the two abilities a stage body carries, written by the
                // script's own spawn function (`Z7F` :34051-:34052) on the stage body it just
                // created. The body is presented with them already (`spell_world`: `A904` 1,
                // `A04Q` `story::rv_level`), and the map's `Rv` reads 21 after `main`, so the
                // script's write lands on the level the body already has and is a no-op. (`Rv` is
                // not the spawn counter: `rv` (:640) and `Rv` (:641) are two globals, because JASS
                // variable names are case-sensitive - see the checkpoint-25 correction in the
                // notes and `engine-external:jass-case-sensitive`.)
                let stage_ability = host
                    && self.caps.stage_script
                    && (ability == A904 || ability == A04Q)
                    && self.world(st, &unit).is_some_and(|w| matches!(w.body, Body::Stage));
                // FOUNDATION checkpoint 29: the three level-carrying rows a handler writes to a body
                // ([`A04P`], [`A04R`], [`A11S`]). Each one's script role is its level, so the write is
                // the whole answer: the level is clamped to the row's `alev` (from `war3map.w3a`, in the
                // caller's `max_level`), recorded as [`Effect::Level`], and kept per body key so a later
                // `GetUnitAbilityLevel` answers it. What the port does not claim is each row's own
                // engine effect - A04P's armour ladder and A11S's damage-taken scale are terms of the
                // episode's abstract lane model, which still reads only the `A04M` ladder and the round
                // stamp (checkpoint 29 residuals); A04R's `isr2` magic-damage ladder has no term at all.
                let body_level = (host && self.caps.body_ability_write && matches!(ability, A04P | A04R | A11S))
                    || (host && self.caps.lane_stacks && matches!(ability, A04N | A04O | A04Q))
                    || (host && self.caps.ability_rows && matches!(ability, A0V2 | A0V3 | A0V8 | A0V9 | A0A1));
                // FOUNDATION checkpoint 31: an `AOae` aura row on a **script dummy** - the marker the
                // map's aura carriers are built from (`UnitAddAbility(d,A0SK)` and 11 more rows). The
                // row's own effect is the area [`Self::collect_auras`] turns into an [`Effect::Aura`]
                // when the dispatch ends, so the level here is just what the dummy holds.
                // FOUNDATION checkpoint 38: an `AHad` armour aura row is the same write with the
                // other payload channel, gated by its own field so the checkpoint-37 answer stays
                // reproducible.
                let dummy_aura = !host
                    && self.caps.dummy_aura
                    && self.auras.get(&ability).is_some_and(|spec| {
                        (spec.armor == 0.0 || self.caps.armor_aura)
                            // FOUNDATION checkpoint 46: an `ACac` command aura is admitted only under
                            // its own field, so the checkpoint-45 configuration keeps refusing the
                            // write where it refused it before.
                            && (spec.damage == 0.0 || self.caps.dummy_command_aura)
                    });
                // FOUNDATION checkpoint 33: an [`ORDER_ONLY_BASES`] row added at runtime to a script
                // dummy - `jko` (:21549-:21555) gives the map's per-player helper `h068` an `Ainf`
                // row and an `Arej` row beside two `AUfa` rows. The row is inert until ordered, and
                // every order that names one is refused in [`Self::order`], so admitting the write
                // adds nothing the port would have to simulate; refusing it only left the creating
                // handler one row short of the ones the port already places.
                let order_only_add = !host && self.caps.dummy_order_add && self.order_only_rows.contains_key(&ability);
                // FOUNDATION checkpoint 47: an `AHbh` row added to a script dummy - the write `QWF`
                // (:25135) makes on the `h06N` dummy it then orders at the body it was built to
                // attack. Only the **pure stun** shape is admitted (no `Hbh2` multiplier, no `Hbh3`
                // bonus, a positive chance and a positive `adur`): that is the whole payload of the
                // map's `A0CX`, priced by the swing the port already charges.
                let dummy_bash = !host
                    && self.caps.bash
                    && self.bashes.get(&ability).is_some_and(|b| {
                        let damage = b.bonus == 0.0 && b.multiplier == 0.0;
                        // FOUNDATION checkpoint 50: a proc that carries damage is admitted too - the
                        // swing prices `Hbh2`/`Hbh3` in `EpisodeState::run_script_attackers`.
                        (damage || self.caps.bash_damage) && b.chance > 0.0 && (b.duration > 0.0 || self.caps.bash_damage)
                    });
                // FOUNDATION checkpoint 47: an `Apxf` row on a script dummy (`XMt` :33038). The
                // row's own volley is [`Self::collect_phoenix_fires`]'s, so the write is only what
                // the dummy holds.
                // FOUNDATION checkpoint 52: a self-only attack-speed aura row written onto (or
                // levelled on) a script dummy - the `SetUnitAbilityLevelSwapped(A1CU,TEo,level)`
                // of `dEo` (:38850). The row's whole payload is the carrier's own swing interval,
                // read in [`Self::dummy_attack`], so the level here is just what the dummy holds.
                let dummy_self_aura = !host && self.caps.self_attack_aura && self.self_auras.contains_key(&ability);
                let dummy_phoenix = !host
                    && self.caps.phoenix_fire
                    && self.phoenix_fires.get(&ability).is_some_and(|p| {
                        p.damage_per_second == 0.0 && p.initial_damage > 0.0 && p.radius > 0.0 && p.cooldown > 0.0
                    });
                if ability != A04M && !castable && !dummy_aura && !dummy_self_aura && !stage_ability && !body_level && !order_only_add && !dummy_bash && !dummy_phoenix
                    // FOUNDATION checkpoint 49: a level write to a row the body does not carry is
                    // the engine's own no-op (`Caps::level_noop`, common.j :17788: the level natives
                    // "cannot be used to add/learn or remove/unlearn an ability"), so the arm below
                    // answers 0 without writing - the same answer `GetUnitAbilityLevel` gives.
                    && !(self.caps.level_noop && name == "SetUnitAbilityLevel" && have == 0)
                {
                    let on = if host { "a world unit" } else { "a dummy" };
                    return Err(VmError::Unsupported(format!("{name} {} on {on}", rawcode(ability))));
                }
                let max = match self.casts.get(&ability) {
                    Some(spec) if castable => spec.levels.len().max(1) as i32,
                    // A self-only aura row carries its own ladder (`A1CU` has six levels), which no
                    // caller's `max_level` table holds.
                    _ if dummy_self_aura => self.self_auras[&ability].len().max(1) as i32,
                    _ => self.max_level.get(&ability).copied().unwrap_or(1).max(1),
                };
                let (level, ret) = if name == "UnitAddAbility" {
                    if have > 0 {
                        (have, Value::Bool(false))
                    } else {
                        (1, Value::Bool(true))
                    }
                } else if have > 0 {
                    // The engine clamps a level write to the ability's `alev`.
                    let l = n(2).clamp(1, max);
                    (l, Value::Int(l))
                } else {
                    (0, Value::Int(0))
                };
                if level > 0 && level != have {
                    if let Some(u) = st.unit_mut(&unit) {
                        u.abilities.insert(ability, level);
                    }
                    if host {
                        if let Some(w) = self.world(st, &unit) {
                            let (target, key) = (w.body, w.key);
                            self.effects.push(Effect::Level { target, key, ability, level });
                        }
                    }
                }
                ret
            }
            // FOUNDATION checkpoint 30: the two level natives the hero handlers use.
            //
            // `UnitRemoveAbility` (common.j :18739: "Removes the ability from target unit", true when
            // the unit had it, false otherwise) is exact wherever the port holds the level: a body's
            // rows are kept per body key and a dummy's on the VM unit, so the row is gone and a later
            // `GetUnitAbilityLevel` answers 0. The two documented exceptions are not modelled: the
            // name-equivalence note ("all different building ability codes like 'AHbu', 'ANbu' are
            // considered equivalent") and the removal-during-cast bug, and neither applies to the rows
            // a handler removes. A row the episode's damage model reads ([`DAMAGE_MODEL_ROWS`]) stays
            // unmodelled: removing `A04M`/`A11S` from a lane row or `A04Q` from the stage would have to
            // unwind that model, so the port refuses rather than reporting a level 0 it does not apply.
            //
            // `IncUnitAbilityLevel` (:17785) returns the new level: one level up, clamped to the row's
            // `alev`. An absent ability is not raised (the level natives cannot add one - :17788 says so
            // for `SetUnitAbilityLevel`), and the documented `maxlevel+1` bug (:17774) is not modelled;
            // the map's one site (`:13908`) raises a `alev` 2 row from 1 to 2, where neither applies.
            "UnitRemoveAbility" | "IncUnitAbilityLevel" if self.caps.ability_rows => {
                let (ability, unit) = (n(1), arg(0));
                let Some(u) = st.unit(&unit) else { return Ok(Value::Bool(false)) };
                let have = u.abilities.get(&ability).copied().unwrap_or(0);
                let host = u.host_key.is_some();
                if host && DAMAGE_MODEL_ROWS.contains(&ability) {
                    return Err(VmError::Unsupported(format!("{name} {} on a world unit", rawcode(ability))));
                }
                let level = if name == "UnitRemoveAbility" {
                    if let Some(u) = st.unit_mut(&unit) {
                        u.abilities.remove(&ability);
                    }
                    0
                } else if have == 0 {
                    return Ok(Value::Int(0));
                } else {
                    let max = self.max_level.get(&ability).copied().unwrap_or(have).max(1);
                    let level = (have + 1).min(max);
                    if let Some(u) = st.unit_mut(&unit) {
                        u.abilities.insert(ability, level);
                    }
                    level
                };
                if host && level != have {
                    if let Some(w) = self.world(st, &unit) {
                        let (target, key) = (w.body, w.key);
                        self.effects.push(Effect::Level { target, key, ability, level });
                    }
                }
                if name == "UnitRemoveAbility" {
                    Value::Bool(have > 0)
                } else {
                    Value::Int(level)
                }
            }
            // FOUNDATION checkpoint 18: common.j `GetPlayerStartLocation`: "If the player has a start
            // location on the map ... it will return the player's ID ... If the player does not have
            // a start location on the map, it will return -1"; the map's `config` assigns them.
            "GetPlayerStartLocation" => Value::Int(arg(0).handle().and_then(|_| st.player_index(&arg(0))).and_then(|p| st.player_starts.get(&p).copied()).unwrap_or(-1)),
            "GetStartLocationX" | "GetStartLocationY" | "GetStartLocationLoc" => {
                let Some(&(x, y)) = st.start_locs.get(&n(0)) else {
                    return Err(VmError::Unsupported(format!("{name} of an undefined start location")));
                };
                match name {
                    "GetStartLocationX" => Value::Real(x),
                    "GetStartLocationY" => Value::Real(y),
                    _ => Value::Handle(st.alloc(HandleObj::Location(x, y))),
                }
            }
            // FOUNDATION checkpoint 18: sounds are presentation. The script's one
            // `GetSoundFileDuration` (`DGo` :4183) feeds only `SetSoundDuration` (:4188/:4198) and no
            // site reads a duration back (no `GetSoundDuration`), so its value cannot reach the
            // simulation; jassdoc marks it `@async` (it "might return different values for different
            // players"). Pinned by `tests::the_sound_duration_feeds_only_the_sound`.
            "GetSoundFileDuration" => Value::Int(0),
            // FOUNDATION checkpoint 18: common.j `GetLocalPlayer` (`@async`) is the client's own
            // player. The simulator is a solo game of `Player(0)` (the only user slot,
            // `GetPlayerSlotState` above), so its client is `Player(0)`; a local-only block runs as
            // that one client would run it.
            "GetLocalPlayer" => st.player(0),
            // common.j `StringHash` = `SStrHash2` ([`crate::jass_vm::string_hash`]).
            "StringHash" => match crate::jass_vm::string_hash(&arg(0).string()) {
                Some(v) => Value::Int(v),
                None => return Err(VmError::Unsupported("StringHash of a non-ASCII string".into())),
            },
            "CreateSound" => Value::Handle(st.alloc(HandleObj::Opaque(name.to_owned()))),
            "SetSoundDuration" | "SetSoundChannel" | "SetSoundVolume" | "SetSoundPitch" | "SetSoundDistances" | "SetSoundDistanceCutoff"
            | "SetSoundConeAngles" | "SetSoundConeOrientation" | "SetSoundPosition" | "AttachSoundToUnit" | "StartSound" | "StopSound"
            | "KillSoundWhenDone" => Value::Null,
            // FOUNDATION checkpoint 18: common.j `GetHeroStr/Agi/Int(whichHero, includeBonuses)` and
            // `GetHeroLevel`. The base value is the level's natural attribute plus permanent script
            // changes (`hero.rs`).
            //
            // FOUNDATION checkpoint 32: `includeBonuses` is answered under [`Caps::hero_bonus`]. The
            // engine adds the attribute bonuses of the hero's items, abilities and buffs to that
            // base, and this map holds no such source: no `war3map.w3a` row is on an attribute-bonus
            // base (`AIam`/`AIsm`/`AIi*`/`Aamk`), none of the 15 `war3map.w3t` items sets an
            // attribute field (`Istr`/`Iagi`/`Iint`; all 15 are `soul`-parented, whose base row the
            // Step43 decode records as a charge counter), and the script never calls `SetHeroStr`,
            // `SetHeroAgi` or `SetHeroInt`. (`ModifyHeroStat`, which it does call 24 times, sets the
            // **base** attributes - a `SET` from another hero or `AIF`'s +10 - and both forms read
            // that base.) So the bonus the port can establish is 0 for every body, and both forms
            // answer the base; a source added later (an attribute item, an `Aamk` skill) would have
            // to be modelled here instead of silently ignored.
            "GetHeroStr" | "GetHeroAgi" | "GetHeroInt" | "GetHeroLevel" => {
                let Some((level, attrs)) = self.world(st, &arg(0)).and_then(|w| w.hero) else {
                    return Err(VmError::Unsupported(format!("{name} of a body without hero state")));
                };
                match name {
                    "GetHeroLevel" => Value::Int(level),
                    _ if arg(1).truthy() && !self.caps.hero_bonus => return Err(VmError::Unsupported(format!("{name} with bonuses"))),
                    "GetHeroStr" => Value::Int(attrs[0] as i32),
                    "GetHeroAgi" => Value::Int(attrs[1] as i32),
                    _ => Value::Int(attrs[2] as i32),
                }
            }
            "IsUnitInRangeLoc" if self.caps.unit_range => {
                // FOUNDATION checkpoint 32: `IsUnitInRangeLoc(whichUnit, whichLocation, distance)`
                // (common.j :18637) is true when the unit's **origin** is within `distance` plus the
                // unit's own collision size of the location. The collision term is the whole point
                // of the family (Hive "Disparity between AoE" 311344, Dr Super Good: "The unit in
                // range of point function does factor in the passed unit's collision size when
                // performing the test"; Hive "[Trigger] Range Indicator!" 347895 uses
                // `IsUnitInRangeLoc(u, p, aoe + source collision)`), and the radius is the type's
                // `ucol` ([`crate::unit::BASE_COLLISION_ROWS`] for a parent). FOUNDATION checkpoint
                // 33: a null location is the map origin, like every other location read
                // (`engine-external:null-location-is-origin`).
                let (x, y) = match st.location(&arg(1)) {
                    Some(point) => point,
                    None if matches!(arg(1), Value::Null) => (0.0, 0.0),
                    None => return Err(st.rt("IsUnitInRangeLoc of a non-location")),
                };
                let distance = r(2);
                let (ux, uy, radius) = match st.unit(&arg(0)) {
                    Some(u) => {
                        let radius = self
                            .collisions
                            .get(&u.type_id)
                            .copied()
                            .ok_or_else(|| VmError::Unsupported("IsUnitInRangeLoc of a type with no collision size".into()))?;
                        (u.x, u.y, radius)
                    }
                    None => return Ok(Value::Bool(false)),
                };
                let dist = ((ux - x).powi(2) + (uy - y).powi(2)).sqrt();
                Value::Bool(dist <= distance + radius)
            }
            // FOUNDATION checkpoint 48: `BlzGetUnitArmor` (common.j :27000) - "Returns TOTAL amount
            // of armor a unit has, including bonus (green) armor from auras, buffs, agility and
            // items". The answer is the number the port's own armour reduction uses, presented per
            // body ([`WorldUnit::armor`], built from [`crate::episode::EpisodeState::lane_armor`] for
            // a lane row and `story_armor` for the stage body), so the script's own armour formulas
            // and the port's damage cannot disagree on one body.
            //
            // Two reads keep refusing, each with its reason: an **army body**, whose defence the
            // port prices nowhere (its lane bodies take every hit and deal none, so no site reads
            // it), and a **script unit**, whose armour would be its type's `udef` through a base-SLK
            // fallback the port's rows do not state - the same fail-closed reading the weapon fields
            // take. Neither shape is reached by the map's four call sites (`xTo` :15900, `KLF` :18241,
            // `aLF` :35385, `uLF` :71761 all read a body their handler was handed).
            "BlzGetUnitArmor" if self.caps.unit_armor => match self.world(st, &arg(0)) {
                Some(w) => match w.armor {
                    Some(armor) => Value::Real(armor as f32),
                    None => return Err(VmError::Unsupported("BlzGetUnitArmor of a body the port does not price".into())),
                },
                None => {
                    if st.unit(&arg(0)).is_some() {
                        return Err(VmError::Unsupported("BlzGetUnitArmor of a script unit".into()));
                    }
                    Value::Real(0.0)
                }
            },
            "GetUnitState" | "GetWidgetLife" => {
                let state = if name == "GetWidgetLife" { 0 } else { n(1) };
                match self.world(st, &arg(0)) {
                    // common.j: `UNIT_STATE_LIFE` = ConvertUnitState(0), `MAX_LIFE` 1, `MANA` 2,
                    // `MAX_MANA` 3.
                    Some(w) if state <= 1 && !w.life_known => {
                        return Err(VmError::Unsupported(format!("GetUnitState {state} of an unmodelled unit")))
                    }
                    Some(w) if state == 0 => Value::Real(self.life_set.get(&w.key).copied().unwrap_or(w.life)),
                    Some(w) if state == 1 => Value::Real(w.max_life),
                    Some(w) if (state == 2 || state == 3) && w.mana.is_some() => {
                        let (mana, max) = w.mana.unwrap_or_default();
                        Value::Real(if state == 3 { max } else { self.mana_set.get(&w.key).copied().unwrap_or(mana) })
                    }
                    Some(_) => return Err(VmError::Unsupported(format!("GetUnitState {state}"))),
                    None => Value::Real(0.0),
                }
            }
            "SetUnitState" => {
                let state = n(1);
                match self.world(st, &arg(0)) {
                    Some(w) if state == 2 && w.mana.is_some() => {
                        let max = w.mana.unwrap_or_default().1;
                        let value = r(2).clamp(0.0, max.max(0.0));
                        let (key, target) = (w.key, w.body);
                        self.mana_set.insert(key, value);
                        self.effects.push(Effect::Mana { target, value });
                    }
                    // Army units only as a counter that stays alive (a kill is not modelled).
                    Some(w) if state == 0
                        && w.life_known
                        && (matches!(w.body, Body::Lane(_)) || (matches!(w.body, Body::Army(_)) && r(2) > 0.405)) =>
                    {
                        let value = r(2).clamp(0.0, w.max_life);
                        let (key, target) = (w.key, w.body);
                        self.life_set.insert(key, value);
                        self.effects.push(Effect::Life { target, value });
                    }
                    Some(_) => return Err(VmError::Unsupported(format!("SetUnitState {state}"))),
                    None => {}
                }
                Value::Null
            }
            "IsUnitType" => {
                let class = self.unit_types.get(&n(1)).copied();
                match (self.world(st, &arg(0)), class) {
                    (Some(w), Some("dead")) => Value::Bool(w.life <= 0.405),
                    (Some(w), Some(c)) => Value::Bool(w.classes.contains(c)),
                    // FOUNDATION checkpoint 23: a killed script dummy is dead (common.j :16810). Before
                    // checkpoint 23 no dummy could die, so this arm never answered differently.
                    (None, Some("dead")) => Value::Bool(st.unit(&arg(0)).is_some_and(|u| u.dead)),
                    (None, Some(_)) => Value::Bool(false),
                    (_, None) => return Err(VmError::Unsupported(format!("IsUnitType {}", n(1)))),
                }
            }
            // FOUNDATION checkpoint 38: `UnitCountBuffsEx` (common.j :18888). Its own note
            // (:18873-:18882) is the answer's definition - a filter over the unit's buffs, never a
            // removal (the `@bug` note :18884 says its criteria differ from `UnitRemoveBuffsEx`'s,
            // which is the only thing that does remove). The port holds exactly the buffs a dispatch
            // landed on a body ([`crate::spell::Buff`], presented per world key), so the count reads
            // that store:
            //
            // * polarity: the map's own call site passes both `removePositive` and `removeNegative`
            //   (`UnitCountBuffsExBJ(bj_BUFF_POLARITY_EITHER, ...)`, `Y4o` :33422), which the note
            //   says includes both - and `both false` does too, so the polarity word only narrows
            //   when exactly one of the two is set.
            // * magic/physical: `both false` includes everything (:18860); `magic` alone keeps only
            //   magical buffs and `physical` alone only physical ones, and `both true` includes
            //   nothing. Every buff the port lands is a dummy cast's (a spell), i.e. magical, so
            //   `physical` without `magic` has nothing to count.
            // * timed life / aura / auto-dispel: the map's call passes `bTLife`/`bAura` true and
            //   `autoDispel` false, each of which includes the port's (non-timed-life, non-aura,
            //   dispelable-by-a-dispel) buffs; `timedLife`/`aura` **false** would exclude a class the
            //   port never lands, so no counted buff changes either way. `autoDispel` true is the one
            //   narrowing the port cannot evaluate (it holds no dispel-ability classification of a
            //   buff) and it rolls back instead of guessing.
            "UnitCountBuffsEx" if self.caps.buff_count => {
                let flag = |i: usize| a.get(i).is_some_and(|v| v.truthy());
                let (pos, neg, magic, physical) = (flag(1), flag(2), flag(3), flag(4));
                let auto_dispel = flag(7);
                if auto_dispel {
                    return Err(VmError::Unsupported("UnitCountBuffsEx autoDispel".into()));
                }
                match self.world(st, &arg(0)) {
                    Some(w) => {
                        if magic && physical {
                            return Ok(Value::Int(0));
                        }
                        if physical && !magic {
                            return Ok(Value::Int(0));
                        }
                        let now = st.now;
                        let count = w
                            .buffs
                            .values()
                            .filter(|buff| buff.active(now))
                            .filter(|buff| {
                                let negative = buff.kind.negative();
                                if !pos && !neg {
                                    return true;
                                }
                                (pos && !negative) || (neg && negative)
                            })
                            .count();
                        Value::Int(count as i32)
                    }
                    // A script dummy: the port lands no buff on one (checkpoint 23's "a dummy's cast
                    // is instantaneous" and every admitted cast targets a body), so the count is 0.
                    None => Value::Int(0),
                }
            }
            "UnitDamageTarget" => {
                if let Some(w) = self.world(st, &arg(1)) {
                    let (body, life, invuln) = (
                        w.body,
                        self.life_set.get(&w.key).copied().unwrap_or(w.life),
                        w.classes.contains("invulnerable"),
                    );
                    if life > 0.405 && !invuln {
                        self.damage(body, r(2), n(5), n(6));
                    }
                }
                Value::Bool(true)
            }
            "UnitDamagePoint" => {
                // common.j `UnitDamagePoint(source, delay, radius, x, y, amount, ...)`: the area hit
                // lands `delay` seconds later at the point; the timer queue runs it then.
                if r(1) > 0.0 {
                    st.timer_seq += 1;
                    let seq = st.timer_seq;
                    let mut args = a.to_vec();
                    args[1] = Value::Real(0.0);
                    st.delayed.push((st.now + f64::from(r(1)), seq, args));
                    return Ok(Value::Bool(true));
                }
                let (radius, x, y, amount) = (r(2), r(3), r(4), r(5));
                let hit: Vec<Body> = self
                    .units
                    .iter()
                    .filter(|u| {
                        u.life > 0.405
                            && !u.classes.contains("invulnerable")
                            && ((u.x - x).powi(2) + (u.y - y).powi(2)).sqrt() <= radius
                    })
                    .map(|u| u.body)
                    .collect();
                for body in hit {
                    self.damage(body, amount, n(8), n(9));
                }
                Value::Bool(true)
            }
            "CreateUnit" | "CreateUnitAtLoc" => {
                let ty = n(1);
                // FOUNDATION checkpoint 52: a creation whose unit type is the empty rawcode makes no
                // unit and answers null (`engine-external:undefined-create`). The map's `iJt` reads
                // an unset array element (`mv[-2]` -> `mv[0]`, `G9o` :13363 leaves it unset) for a
                // body whose `uacq` is 0-2, and every statement after the call is the engine's own
                // no-op on a null unit.
                if ty == 0 && self.caps.undefined_create {
                    return Ok(Value::Null);
                }
                let owner = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                // FOUNDATION checkpoint 24: while the script's own spawn function for stage `k`
                // runs, its `CreateUnit(Player(5),$6e30..,GetRectCenterX(Oc),GetRectCenterY(Oc),
                // bj_UNIT_FACING)` (`Z7F` :34048 and the other thirteen, all `CreateUnit`) **is**
                // the creation of that stage body. The episode's body is already presented, so the
                // call interns its handle (`stage_body_key`) and returns it: everything the spawn
                // function then does - the two ability writes, the `EVENT_UNIT_DAMAGED`
                // registration, the `KMo` timer - happens to the body the episode simulates, and
                // the trigger the script registered is the one a stage hit fires.
                if self.caps.stage_script && name == "CreateUnit" && owner == 5 {
                    let adopts = self.stage_index.filter(|k| {
                        crate::story::STAGES.get(*k).is_some_and(|s| type_id(s.unit) == ty)
                    });
                    if let Some(index) = adopts {
                        let key = stage_body_key(index);
                        if let Some(&h) = st.host_units.get(&key) {
                            return Ok(Value::Handle(h));
                        }
                        return Ok(st.host_unit(key, VmUnit { type_id: ty, owner, x: r(2), y: r(3), facing: r(4), ..Default::default() }));
                    }
                }
                // FOUNDATION checkpoint 32: a type whose kit carries an order-only active
                // (`ORDER_ONLY_BASES`) may be placed too - it does nothing until ordered, and every
                // order for one of its rows is refused in [`Self::order`].
                let kit = self
                    .kits
                    .get(&ty)
                    .or_else(|| if self.caps.dummy_order_only { self.order_only_kits.get(&ty) } else { None })
                    .or_else(|| if self.caps.dummy_noop_kit { self.noop_kits.get(&ty) } else { None })
                    // FOUNDATION checkpoint 38: a kit that carries an `AHad` armour aura needs that
                    // field, so the checkpoint-37 configuration keeps refusing the type.
                    .filter(|rows| rows.iter().all(|id| self.auras.get(id).is_none_or(|spec| spec.armor == 0.0 || self.caps.armor_aura)));
                // FOUNDATION checkpoint 44: a type whose payload is its **own auto-attack**
                // ([`ArmedDummy`]). Its `uabi` rows are the ones the port models beside the weapon
                // (aura rows, stat-free rows, order-only rows), so the created dummy is presented
                // with them - `collect_auras` then finds its aura the way it finds any carrier's.
                // Its own weapon is not an ability, so nothing here has to describe it: the swings
                // start when a handler orders it to attack ([`Self::dummy_attack`]).
                let armed = self
                    .armed
                    .get(&ty)
                    .filter(|_| self.caps.dummy_attack)
                    .filter(|a| a.abilities.iter().all(|id| self.auras.get(id).is_none_or(|spec| spec.armor == 0.0 || self.caps.armor_aura)));
                let kit = kit.or(armed.map(|a| &a.abilities));
                if !self.inert.contains(&ty) && kit.is_none() {
                    return Err(VmError::Unsupported(format!("dummy {} carries abilities", rawcode(ty))));
                }
                let abilities: crate::jass_vm::AbilityMap = kit.into_iter().flatten().map(|a| (*a, 1)).collect();
                let (x, y, facing) = if name == "CreateUnit" {
                    (r(2), r(3), r(4))
                } else {
                    // A null location (a global the unmodelled init never set, e.g. `mEF`'s
                    // `LoadLocationHandle(ZR,..)` `:60497`) stays refused. FOUNDATION checkpoint 33
                    // answers a null **read** as the map origin, but the citation is about reads
                    // ("most natives treat null as a location of (0,0)"), and placing a dummy at
                    // the origin is a number the port would be guessing at, not reading.
                    // FOUNDATION checkpoint 36 answers the creation too: the engine keeps the unit
                    // and puts it at the map's centre (Hive 352045: "when you attempt to create a
                    // Unit at a Point that doesn't exist ... it'll instead default to the center of
                    // the map. This is a safety precaution that ensures that you always Create the
                    // unit"), so the port places it at the origin - the same point a null location
                    // reads as (checkpoint 33). The four sites the census names are all effect
                    // dummies whose slot units were null (`jBF(as,2,GetUnitLoc(LoadUnitHandle(..)))`
                    // writes a null location, `:24630`-`:24631`), and the dummy's position after the
                    // creation is read nowhere in those paths.
                    match st.location(&arg(2)) {
                        Some(xy) => (xy.0, xy.1, r(3)),
                        None if self.caps.null_create => (0.0, 0.0, r(3)),
                        None => return Err(VmError::Unsupported("CreateUnitAtLoc of a null location".into())),
                    }
                };
                st.new_unit(VmUnit { type_id: ty, owner, x, y, facing, abilities, ..Default::default() })
            }
            // FOUNDATION checkpoint 52: `SetUnitPathing(u,false)` - the statement `iJt` makes on a
            // unit its own `CreateUnit` may have left null. The engine's own answer to a null unit
            // argument is to change nothing, and the port's other null-unit arms already take that
            // shape; a **real** unit's pathing flag (the port models no collision for a script body,
            // and a lane row's walk is the lane model's) stays refused rather than being called a
            // no-op it is not.
            "SetUnitPathing" if self.caps.undefined_create => {
                if st.unit(&arg(0)).is_some() {
                    return Err(VmError::Unsupported("SetUnitPathing of a unit".into()));
                }
                Value::Null
            }
            "UnitApplyTimedLife" => {
                if let Some(u) = st.unit_mut(&arg(0)) {
                    if u.host_key.is_some() {
                        return Err(VmError::Unsupported("timed life on a world unit".into()));
                    }
                    u.timed_life = Some(r(2));
                }
                Value::Null
            }
            // FOUNDATION checkpoint 22: the unit-event dispatcher and the body-state natives. Every
            // arm is gated by `Caps`, so under the pinned configuration these names keep answering
            // `Unsupported` exactly as they did before checkpoint 22 and no measured set can move.
            "TriggerRegisterUnitEvent" if self.caps.unit_events => {
                // common.j :15715 `TriggerRegisterUnitEvent(whichTrigger, whichUnit, whichEvent)`:
                // the trigger is dispatched for that one unit's event. All 22 map sites (`:4174`,
                // `:7514`, `:7849`, `:10080`, `:12327-:12328`, `:34055`, `:34071`, ...) are `call`
                // statements, so the returned `event` handle is never read; it is still allocated
                // as its declared type.
                if let (Some(t), Some(u)) = (arg(0).handle(), arg(1).handle()) {
                    let event = n(2);
                    if let Some(HandleObj::Trigger(tr)) = st.handle_mut(t) {
                        tr.unit_events.push((u, event));
                    }
                }
                Value::Handle(st.alloc(HandleObj::Opaque("unitevent".to_owned())))
            }
            "GetEventDamage" if self.caps.unit_events => Value::Real(st.ctx.damage),
            "GetEventDamageSource" if self.caps.unit_events => st.ctx.damage_source.map(Value::Handle).unwrap_or(Value::Null),
            "GetOrderedUnit" if self.caps.unit_events => st.ctx.trigger_unit.map(Value::Handle).unwrap_or(Value::Null),
            "GetIssuedOrderId" if self.caps.unit_events => Value::Int(st.ctx.order),
            "GetOrderTargetUnit" if self.caps.unit_events => st.ctx.order_target.map(Value::Handle).unwrap_or(Value::Null),
            "GetOrderPointX" if self.caps.unit_events => Value::Real(st.ctx.order_point.map_or(0.0, |p| p.0)),
            "GetOrderPointY" if self.caps.unit_events => Value::Real(st.ctx.order_point.map_or(0.0, |p| p.1)),
            "SetUnitX" | "SetUnitY" if self.caps.unit_position => {
                let target = arg(0);
                match st.unit(&target).map(|u| u.host_key) {
                    // common.j :16905 `SetUnitX`/`:16920 `SetUnitY`: "This is a low level call and
                    // ignores all pathing". A script dummy's position is the VM's own, so the write
                    // is exact. A world body's is the episode's, and the FOUNDATION checkpoint-37
                    // answer splits by body (see [`Caps::body_motion`]): an army body's coordinate is
                    // a two-number station the episode owns, so the write lands there; a lane row
                    // walks a one-number track ([`crate::spell::Body::Lane`] -> `pos_at`) and the
                    // stage stands at the layer's own point, so neither can hold an arbitrary (x, y)
                    // and both keep refusing rather than being moved to a guessed station.
                    Some(Some(key)) if self.caps.body_motion => {
                        let Some((body, x, y)) = self
                            .units
                            .iter()
                            .find(|u| u.key == key)
                            .map(|u| (u.body, u.x, u.y))
                        else {
                            return Err(VmError::Unsupported(format!("{name} on a world unit")));
                        };
                        // FOUNDATION checkpoint 52: a lane row's write is carried as the offset its
                        // own track point no longer explains ([`Caps::lane_position`]). The world
                        // list already presents the row at track + offset, so the other coordinate
                        // of a half-write (`SetUnitY` alone) is the one the script would read.
                        if let Body::Lane(_) = body {
                            if !self.caps.lane_position {
                                return Err(VmError::Unsupported(format!("{name} on a lane body")));
                            }
                            let current = st.unit(&target).map(|u| (u.x, u.y)).unwrap_or((x, y));
                            let value = r(1);
                            let (nx, ny) = if name == "SetUnitY" { (current.0, value) } else { (value, current.1) };
                            if let Some(u) = st.unit_mut(&target) {
                                u.x = nx;
                                u.y = ny;
                            }
                            self.effects.push(Effect::Position { target: body, key, x: nx, y: ny });
                            return Ok(Value::Null);
                        }
                        if !matches!(body, Body::Army(_)) {
                            let what = if matches!(body, Body::Lane(_)) { "lane body" } else { "stage body" };
                            return Err(VmError::Unsupported(format!("{name} on a {what}")));
                        }
                        // The other coordinate is the body's *current* one, which may be a write
                        // earlier in this dispatch (the world list still holds the episode's own).
                        let current = st.unit(&target).map(|u| (u.x, u.y)).unwrap_or((x, y));
                        let value = r(1);
                        let (nx, ny) = if name == "SetUnitY" { (current.0, value) } else { (value, current.1) };
                        if let Some(u) = st.unit_mut(&target) {
                            u.x = nx;
                            u.y = ny;
                        }
                        self.effects.push(Effect::Position { target: body, key, x: nx, y: ny });
                    }
                    Some(Some(_)) => return Err(VmError::Unsupported(format!("{name} on a world unit"))),
                    Some(None) => {
                        let value = r(1);
                        if let Some(u) = st.unit_mut(&target) {
                            if name == "SetUnitY" {
                                u.y = value;
                            } else {
                                u.x = value;
                            }
                        }
                    }
                    // A null unit is a no-op, the way the pinned `SetUnitUserData` arm treats one:
                    // the map's `:5201` passes a unit local that a failed creation left null.
                    None => {}
                }
                Value::Null
            }
            "SetUnitUserData" if self.caps.user_data => {
                let target = arg(0);
                match st.unit(&target).map(|u| u.host_key) {
                    Some(Some(_)) => {
                        let value = n(1);
                        if let Some(u) = st.unit_mut(&target) {
                            u.user_data = value;
                        }
                        if let Some(w) = self.world(st, &target) {
                            let (body, key) = (w.body, w.key);
                            self.effects.push(Effect::UserData { target: body, key, value });
                        }
                    }
                    Some(None) => {
                        if let Some(u) = st.unit_mut(&target) {
                            u.user_data = n(1);
                        }
                    }
                    // A null unit is a no-op (the pinned arm below does the same).
                    None => {}
                }
                Value::Null
            }
            "GetUnitMoveSpeed" if self.caps.move_speed => match self.world(st, &arg(0)).map(|w| (w.type_id, w.move_speed, w.buffs.values().any(|b| matches!(b.kind, BuffKind::Slow { .. } | BuffKind::Purge { .. })))) {
                // The port holds its own `Aslo` slows, so a slowed body's speed is not the type's
                // base value; how the engine composes the two is not established here.
                Some((_, _, true)) => return Err(VmError::Unsupported("GetUnitMoveSpeed of a slowed body".into())),
                Some((_, Some(speed), false)) => Value::Real(speed),
                // FOUNDATION checkpoint 34: a type that leaves `umvs` alone stands in its
                // parent's `UnitBalance.slk` `spd` row (Hive "Movement Speed Issues", 256128:
                // "base: spd value in the object editor", `GetUnitMoveSpeed` returns that base
                // while no bonus applies). The 16 base rows are [`crate::unit::BASE_SPEED_ROWS`];
                // a parent outside them still rolls back.
                Some((ty, None, false)) if self.caps.speed_base => match self.speeds.get(&ty) {
                    Some(speed) => Value::Real(*speed),
                    None => return Err(VmError::Unsupported("GetUnitMoveSpeed of a type with no speed row".into())),
                },
                Some((_, None, false)) => return Err(VmError::Unsupported("GetUnitMoveSpeed of a type with no umvs".into())),
                None => return Err(VmError::Unsupported("GetUnitMoveSpeed of a non-world unit".into())),
            }
            // FOUNDATION checkpoint 34: all five map sites (`CFF` :7955-:7991) write the effect
            // dummies they created lines earlier, and no site reads a dummy's speed back (all nine
            // `GetUnitMoveSpeed` sites read a world body - pinned by
            // `spell::tests::every_move_speed_read_site_targets_a_world_body`), so the write is
            // accepted and read by nothing, the shape checkpoint 29's body pause took. A world
            // body keeps refusing: its speed is the episode's geometry, and no map site names one.
            "SetUnitMoveSpeed" if self.caps.speed_write => {
                if self.world(st, &arg(0)).is_some() {
                    return Err(VmError::Unsupported("SetUnitMoveSpeed of a world unit".into()));
                }
                if arg(0).handle().is_none() {
                    return Err(VmError::Unsupported("SetUnitMoveSpeed of a null unit".into()));
                }
                // FOUNDATION checkpoint 52: the write is kept on the dummy - it is the speed a
                // `move` order walks at ([`Caps::dummy_march`]). Before this checkpoint the value
                // was dropped, so every walk would have had to use the type's own `umvs`.
                if let Some(u) = st.unit_mut(&arg(0)) {
                    u.move_speed = Some(r(1));
                }
                Value::Null
            }
            // FOUNDATION checkpoint 26: `GetUnitAcquireRange` (:17065) of a world body, the read
            // `fPt` (:5228) makes to turn the attacker's order into a target check.
            "GetUnitAcquireRange" if self.caps.acquire_range => match self.world(st, &arg(0)) {
                Some(w) => match w.acquire_range {
                    Some(range) => Value::Real(range),
                    None => return Err(VmError::Unsupported("GetUnitAcquireRange of a type with no uacq".into())),
                },
                // FOUNDATION checkpoint 44: an **armed** script dummy answers its own type's
                // acquisition range - the `uacq` its `w3u` row writes (h08H 150, h06N 650, ...),
                // else its parent's weapon row. `fPt` (:5228) reads it right after the attack order a
                // handler gives such a dummy, so without the answer the order cannot be followed by
                // the script's own target check.
                None => match st.unit(&arg(0)).and_then(|u| self.armed.get(&u.type_id)) {
                    Some(armed) => Value::Real(armed.acquire),
                    // Any other script dummy's type is a weaponless base (`ewsp`), whose row carries
                    // no acquisition range; nothing in the sample reads one either.
                    None => return Err(VmError::Unsupported("GetUnitAcquireRange of a non-world unit".into())),
                },
            },
            // FOUNDATION checkpoint 29: common.j :17090 `GetUnitDefaultAcquireRange` - the range the
            // unit *type* carries, which `:36777` (`R2I(TJt)-2`) and `:74648`
            // (`R2I(vJt)-Mto(3,5)`) turn into a spawn-row/level index. The port models no
            // `SetUnitAcquireRange` (the script holds no such call), so the body's current range and
            // its default are the same number here; the arm says that rather than inventing a
            // difference. A type with no `uacq` and no weapon row, and a script dummy, stay
            // unmodelled exactly as in the `GetUnitAcquireRange` arm above.
            "GetUnitDefaultAcquireRange" if self.caps.default_values => match self.world(st, &arg(0)) {
                Some(w) => match w.acquire_range {
                    Some(range) => Value::Real(range),
                    None => return Err(VmError::Unsupported("GetUnitDefaultAcquireRange of a type with no uacq".into())),
                },
                None => return Err(VmError::Unsupported("GetUnitDefaultAcquireRange of a non-world unit".into())),
            },
            // FOUNDATION checkpoint 29: common.j :17109 `GetUnitDefaultPropWindow`, "a unit's default
            // propulsion window angle in degrees" - the one prop-window native that is not in
            // radians (`:17105` spells the conversion out). Answered from the same row the
            // checkpoint-28 pair resolves, in that row's own unit, with no script write applied.
            "GetUnitDefaultPropWindow" if self.caps.default_values => match self.world(st, &arg(0)) {
                Some(w) => match w.prop_window_default {
                    Some(degrees) => Value::Real(degrees),
                    None => return Err(VmError::Unsupported("GetUnitDefaultPropWindow of a type with no prop window".into())),
                },
                None => return Err(VmError::Unsupported("GetUnitDefaultPropWindow of a non-world unit".into())),
            },
            // FOUNDATION checkpoint 28: common.j :17073-:17079 `GetUnitPropWindow` of a world body,
            // "a unit's propulsion window angle in radians". The eight map reads are the freeze
            // guard `GetUnitPropWindow(u)*bj_RADTODEG != 64.` (:7749, :17235, :27600, :31079,
            // :32920, :74553, :77516, :77572), so the answer is the value the episode presents: the
            // value a write in this dispatch set, else the body's own ([`WorldUnit::prop_window`],
            // the type's `uprw` or its parent's `propWin` in radians).
            "GetUnitPropWindow" if self.caps.prop_window => match self.world(st, &arg(0)) {
                Some(w) => match self.prop_window_set.get(&w.key).copied().or(w.prop_window) {
                    Some(value) => Value::Real(value),
                    None => return Err(VmError::Unsupported("GetUnitPropWindow of a type with no prop window".into())),
                },
                // A script dummy's prop window is not read anywhere in the script (all 8 reads are
                // of `GetTriggerUnit()`, a world body), so a dummy read stays unmodelled.
                None => return Err(VmError::Unsupported("GetUnitPropWindow of a non-world unit".into())),
            },
            // FOUNDATION checkpoint 28: common.j :17014-:17037 `SetUnitPropWindow(u, radians)`. The
            // map calls it only as Blizzard.j `SetUnitPropWindowBJ(u, degrees)` (:8380-:8390), which
            // clamps to [1, 359] and converts; the write lands on the body and is carried back as
            // [`Effect::PropWindow`] so a later attack's guard reads the same value.
            "SetUnitPropWindow" if self.caps.prop_window => {
                match self.world(st, &arg(0)) {
                    Some(w) => {
                        let (key, body) = (w.key, w.body);
                        let value = r(1);
                        self.prop_window_set.insert(key, value);
                        self.effects.push(Effect::PropWindow { target: body, key, value });
                    }
                    // A script dummy's window is not a state the port holds (a dummy has no
                    // movement gate to read it back from); a null unit is a no-op.
                    None if arg(0).handle().is_some() => {
                        return Err(VmError::Unsupported("SetUnitPropWindow of a non-world unit".into()))
                    }
                    None => {}
                }
                Value::Null
            }
            "GetUnitCurrentOrder" if self.caps.current_order => {
                let target = arg(0);
                match st.unit(&target).map(|u| (u.host_key, u.order)) {
                    // `GetUnitCurrentOrder` (common.j :19184) of a world body. Since checkpoint 26
                    // the answer is the order the episode holds for that body
                    // ([`WorldUnit::order`]): the script's own last write to it, or 0 when the
                    // port, which issues an attack order to nobody, has nothing else to report.
                    Some((Some(_), _)) if self.caps.body_order => {
                        match self.world(st, &target).and_then(|w| w.order) {
                            Some(id) => Value::Int(id),
                            // The episode is walking this body under the player's own order, so the
                            // engine's answer would be that order and the port does not hold its id.
                            None => return Err(VmError::Unsupported("GetUnitCurrentOrder of a body the episode is moving".into())),
                        }
                    }
                    // Under an earlier caps set a body's order is not answered at all.
                    Some((Some(_), _)) => return Err(VmError::Unsupported("GetUnitCurrentOrder of a world body".into())),
                    Some((None, order)) => Value::Int(order),
                    // A null unit has no order.
                    None => Value::Int(0),
                }
            }
            "SetUnitUserData" => {
                if let Some(u) = st.unit_mut(&arg(0)) {
                    if u.host_key.is_some() {
                        return Err(VmError::Unsupported("SetUnitUserData on a world unit".into()));
                    }
                    u.user_data = n(1);
                }
                Value::Null
            }
            "GetUnitUserData" => Value::Int(st.unit(&arg(0)).map(|u| u.user_data).unwrap_or(0)),
            // FOUNDATION checkpoint 25: the order-id family ([`CP25_NATIVES`]). The encoding is
            // [`order_id`]'s, the same one the initialisation host answers 0 for (common.j :1749:
            // "Do not use this in a global initialisation (map init) as it returns 0 there").
            "OrderId" if self.caps.order_ids => Value::Int(order_id(&arg(0).string())),
            "String2OrderIdBJ" if self.caps.order_ids => Value::Int(string2_order_id(&arg(0).string())),
            "UnitId" if self.caps.order_ids => Value::Int(unit_id(&arg(0).string())),
            // common.j :1772 / :1790: both `*2String` natives carry `@bug Always returns null after
            // the game is loaded`, and `OrderId2String`'s body adds "Returns empty string in this
            // case" for an id with no text form. A dispatch runs after the map is loaded, so the
            // empty string is the documented answer.
            "OrderId2String" | "UnitId2String" if self.caps.order_ids => Value::Str(Arc::from("")),
            // FOUNDATION checkpoint 39: the by-id family's **location** form joins the decoder. The
            // engine's four by-id natives differ only in how the target travels - an id plus a
            // unit, an id plus two reals, an id plus a location, an id alone (common.j :19053
            // `IssueImmediateOrderById`, :19083 `IssuePointOrderById`, :19093
            // `IssuePointOrderByIdLoc`, :19103 `IssueTargetOrderById`) - so decoding the id is the
            // same lookup for all four and the decoded name runs the string form's own path. Under
            // the checkpoint-38 configuration the `Loc` form keeps its refusal (the bare native
            // name, the census key checkpoints 35-38 recorded), which is why it is gated on its own
            // [`Caps::point_order_loc`] rather than joining the arm unconditionally.
            "IssueTargetOrderById" | "IssuePointOrderById" | "IssuePointOrderByIdLoc" | "IssueImmediateOrderById"
                if self.caps.order_ids && (name != "IssuePointOrderByIdLoc" || self.caps.point_order_loc) =>
            {
                let id = n(1);
                // The engine looks the order up by id. The port owns every id the script can
                // compute, so the six registered engine orders come from the table and every other
                // id from the script's own literals ([`order_names`]); an id neither names (the
                // unit-id form, or a value read back from the engine) rolls back.
                let order: String = match order_name(id) {
                    Some(name) => name.to_owned(),
                    None => match self.order_names.get(&id) {
                        Some(name) => name.clone(),
                        None => return Err(VmError::Unsupported(format!("{name} of the id {id}"))),
                    },
                };
                // Only the unit-target form has a modelled cast ([`WorldHost::order`]); the point
                // and immediate forms are unmodelled there for every order string too, so they
                // report the same reason their string counterparts do. FOUNDATION checkpoint 27:
                // the immediate form is now routed as its string counterpart, because a world
                // body answers one immediate order (`metamorphosis`, and `holdposition` since
                // checkpoint 26). FOUNDATION checkpoint 30: the point form is routed too - the map's
                // `dreadlordinferno` casts are all `IssuePointOrderById(d,OrderId("dreadlordinferno"),x,y)`.
                // FOUNDATION checkpoint 39: `IssuePointOrderByIdLoc` carries the point as a
                // **location handle** instead of two reals, so it is routed to
                // `IssuePointOrderLoc` - the string form whose point arm is what
                // [`WorldHost::inferno`] and [`WorldHost::carrion_wave`] already read a handle from.
                let plain = match name {
                    "IssueTargetOrderById" => "IssueTargetOrder",
                    "IssueImmediateOrderById" => "IssueImmediateOrder",
                    "IssuePointOrderById" => "IssuePointOrder",
                    "IssuePointOrderByIdLoc" => "IssuePointOrderLoc",
                    _ => return Err(VmError::Unsupported(format!("{name} {order}"))),
                };
                let mut by_string = a.to_vec();
                by_string[1] = Value::Str(Arc::from(order.as_str()));
                self.order(st, plain, &by_string)?
            }
            "IssueTargetOrder" | "IssuePointOrder" | "IssuePointOrderLoc" | "IssueImmediateOrder" => self.order(st, name, a)?,
            // FOUNDATION checkpoint 55: the multiboard family (
            // `engine-external:multiboard-item`). `MultiboardGetItem` answers a **new opaque handle
            // per call** over the (row, column) cell - "Acquires and returns a new handle for the
            // multiboard cell", "The handle is different even if you retrieve the same cell" - and
            // every other native of the family writes that view rather than a body or a number
            // ("Cell data lives on the board, not on the item view"). The port keeps no board, so
            // the handle carries only the cell's coordinates: nothing in this script reads a cell
            // back (the one reader is `h040`'s own machine, which writes the text it just built).
            "MultiboardGetItem" if self.caps.multiboard_item => {
                if st.unit(&arg(0)).is_some() {
                    return Err(st.rt("multiboard read of a unit"));
                }
                let board = arg(0).handle().unwrap_or(0);
                Value::Handle(st.alloc(HandleObj::Opaque(format!("multiboarditem:{board}:{}:{}", n(1), n(2)))))
            }
            name if self.caps.multiboard_item
                && (name == "MultiboardReleaseItem"
                    || name.starts_with("MultiboardSet")
                    || name == "MultiboardDisplay"
                    || name == "MultiboardMinimize"
                    || name == "MultiboardClear") =>
            {
                // A write to the board's own store, or a display switch, neither of which is a body
                // or a number the episode simulates.
                Value::Null
            }
            "UnitRemoveBuffs" => {
                let (positive, negative) = (a.get(1).is_some_and(|v| matches!(v, Value::Bool(true))), a.get(2).is_some_and(|v| matches!(v, Value::Bool(true))));
                if let Some(w) = self.world(st, &arg(0)) {
                    // Positive buffs the port does not hold as `Buff`s (berserk, auras, item
                    // buffs) would be stripped too; only a negative strip is modelled.
                    if positive {
                        return Err(VmError::Unsupported("UnitRemoveBuffs of positive buffs".into()));
                    }
                    let (key, target) = (w.key, w.body);
                    let mut held: BTreeMap<i32, Buff> = w.buffs.clone();
                    for (id, b) in self.buff_set.get(&key).into_iter().flatten() {
                        match b {
                            Some(b) => held.insert(*id, *b),
                            None => held.remove(id),
                        };
                    }
                    let now = st.now;
                    let gone: Vec<i32> = held.iter().filter(|(_, b)| b.active(now) && b.kind.negative() && negative).map(|(id, _)| *id).collect();
                    for id in gone {
                        self.buff_set.entry(key).or_default().insert(id, None);
                        if id != 0 {
                            if let Some(u) = st.unit_mut(&arg(0)) {
                                u.abilities.remove(&id);
                            }
                        }
                    }
                    if negative {
                        self.effects.push(Effect::Unbuff { target, key, positive, negative });
                    }
                }
                Value::Null
            }
            // FOUNDATION checkpoint 23: the natives a dispatch answers from the port's own objects,
            // or that nothing in the script reads back. Each arm is gated by `Caps`, so a
            // configuration without them answers `Unsupported` exactly as before.
            "IsUnitOwnedByPlayer" if self.caps.ownership => {
                // common.j :18556: `IsUnitOwnedByPlayer(whichUnit, whichPlayer)` is the owner
                // comparison; both values are the port's own.
                match (st.unit(&arg(0)).map(|u| u.owner), st.player_index(&arg(1))) {
                    (Some(owner), Some(p)) => Value::Bool(owner == p),
                    // A null unit is owned by nobody, and a non-player cannot be an owner.
                    _ => Value::Bool(false),
                }
            }
            // FOUNDATION checkpoint 24: common.j :18690 `GetPlayerController` answers from the
            // map's own `SetPlayerController` writes in `config` (`:84125`-`:84134`); the stage
            // body's damage meter `b7F` (`:36289`) branches on it.
            "GetPlayerController" if self.caps.player_controller => {
                let p = st.player_index(&arg(0)).unwrap_or(-1);
                Value::Enum(st.player_controllers.get(&p).copied().unwrap_or(0))
            }
            // FOUNDATION checkpoint 33: the player-state store's two money counters, the only
            // `SetPlayerState`/`GetPlayerState` pair the port owns.
            //
            // `p = -1` is not a player (the map passes a player local, `Gso`'s `Lso`, that its own
            // branch always fills) - refused rather than stored under a key no player has.
            "GetPlayerState" if self.caps.player_state => {
                let p = st.player_index(&arg(0));
                let state = n(1);
                match (p, state) {
                    (Some(p), PLAYER_STATE_RESOURCE_GOLD | PLAYER_STATE_RESOURCE_LUMBER) => Value::Int(st.player_state(p, state)),
                    (Some(_), other) => {
                        return Err(VmError::Unsupported(format!("GetPlayerState of state {other}")));
                    }
                    (None, _) => return Err(VmError::Unsupported("GetPlayerState of a non-player".into())),
                }
            }
            "SetPlayerState" if self.caps.player_state => {
                let p = st.player_index(&arg(0));
                let state = n(1);
                let value = n(2);
                match (p, state) {
                    (Some(p), PLAYER_STATE_RESOURCE_GOLD | PLAYER_STATE_RESOURCE_LUMBER) => {
                        st.set_player_state(p, state, value);
                        self.effects.push(Effect::PlayerState { player: p, state, value });
                        Value::Null
                    }
                    (Some(_), other) => {
                        return Err(VmError::Unsupported(format!("SetPlayerState of state {other}")));
                    }
                    (None, _) => return Err(VmError::Unsupported("SetPlayerState of a non-player".into())),
                }
            }

            // FOUNDATION checkpoint 35: the tech pair over the VM's per-player tech store. common.j
            // `GetPlayerTechCount` (:19733) answers "For an upgrade: returns player's upgrade level, or
            // 0 if the player has not researched the upgrade at all" (:19703), and
            // `GetPlayerTechResearched` (:19698) is the same lookup as a boolean. Only a rawcode the
            // map's `war3map.w3q` defines as an upgrade is answered: for a **unit type** the same
            // native counts the units a player owns (:19704), which the port does not hold, so an id
            // outside the table keeps rolling back instead of reading 0.
            //
            // `specificonly` changes nothing here: it selects whether dependency equivalents count
            // (`udep`, common.j :19720-:19724), and no `war3map.w3q` row of this map writes `udep` at
            // all (pinned by `spell::tests::no_upgrade_in_the_map_has_dependency_equivalents`), so
            // the two values answer the same level.
            "GetPlayerTechCount" if self.caps.tech_reads => {
                let id = n(1);
                match (st.player_index(&arg(0)), self.upgrades.contains(&id)) {
                    (Some(p), true) => Value::Int(st.player_tech(p, id)),
                    (Some(_), false) => return Err(VmError::Unsupported(format!("GetPlayerTechCount of {}", rawcode(id)))),
                    (None, _) => return Err(VmError::Unsupported("GetPlayerTechCount of a non-player".into())),
                }
            }
            "GetPlayerTechResearched" if self.caps.tech_reads => {
                let id = n(1);
                match (st.player_index(&arg(0)), self.upgrades.contains(&id)) {
                    (Some(p), true) => Value::Bool(st.player_tech(p, id) > 0),
                    (Some(_), false) => return Err(VmError::Unsupported(format!("GetPlayerTechResearched of {}", rawcode(id)))),
                    (None, _) => return Err(VmError::Unsupported("GetPlayerTechResearched of a non-player".into())),
                }
            }
            // A write is the player's level in the upgrade, carried back as [`Effect::Tech`] so the
            // episode can mirror a write to `Player(0)` on the level table it owns.
            "SetPlayerTechResearched" if self.caps.tech_reads => {
                let id = n(1);
                let level = n(2);
                match (st.player_index(&arg(0)), self.upgrades.contains(&id)) {
                    (Some(p), true) => {
                        st.set_player_tech(p, id, level);
                        self.effects.push(Effect::Tech { player: p, upgrade: id, level });
                        Value::Null
                    }
                    (Some(_), false) => return Err(VmError::Unsupported(format!("SetPlayerTechResearched of {}", rawcode(id)))),
                    (None, _) => return Err(VmError::Unsupported("SetPlayerTechResearched of a non-player".into())),
                }
            }
            // FOUNDATION checkpoint 34: the item-charges pair (common.j :16634/:16641). The map's
            // per-player counters (`st`/`on`/`KN`/`mn`/`Yp`) are items, and every read a sampled
            // dispatch makes finds the global still null - the creation sites (`CreateItem` in the
            // exchange handlers, :7556, :25831, :54910, :5630, :66300) are not dispatched - so the
            // engine's null reading is what a dispatch needs: Hive "Zero Item Charges" (352363),
            // Nichilus: "will be evaluated as '(Charges remaining in (No item))' which will evaluate
            // as 0". A write to a null item does nothing the port could read back, the same no-op a
            // null unit's `SetUnitMoveSpeed` is. The dispatch holds no item handle yet (`CreateItem`
            // is not a dispatch answer), so a non-null item still refuses rather than half-answer.
            "GetItemCharges" if self.caps.item_charges => {
                if arg(0).handle().is_none() {
                    Value::Int(0)
                } else {
                    return Err(VmError::Unsupported("GetItemCharges of an item the port does not hold".into()));
                }
            }
            "SetItemCharges" if self.caps.item_charges => {
                if arg(0).handle().is_some() {
                    return Err(VmError::Unsupported("SetItemCharges of an item the port does not hold".into()));
                }
                Value::Null
            }
            "KillUnit" | "RemoveUnit" | "PauseUnit" | "BlzPauseUnitEx" | "ShowUnit" if self.caps.dummy_lifecycle => {
                let target = arg(0);
                match st.unit(&target).map(|u| u.host_key) {
                    // FOUNDATION checkpoint 29: `PauseUnit`/`BlzPauseUnitEx` of a **world body**: the
                    // map's GX phase machines pause the body a spell's animation machine owns and
                    // unpause it at phase 4 (`:6209`/`:6238`, `:7221`/`:7289`, ...), and 28 mentions in
                    // the census stop there. The port accepts the call and stores nothing, which is the
                    // safe structure the checkpoint set out to look for: a paused body has no activity
                    // gate here (the port's lane damage is not per-attack, the same residual checkpoint
                    // 28 recorded for the prop window), so there is nothing a mid-machine rollback could
                    // leave frozen; and no dispatch reads a body's pause state - the script's only two
                    // `IsUnitPaused` reads (`:27133`, `:27142`) sit inside the group-enum action `S1o`
                    // and no handler in the 400-dispatch sample reaches one (the census never names
                    // `IsUnitPaused`) - so there is no value to answer either. `IsUnitPaused` stays
                    // unmodelled, so a path that did read one would roll back rather than be told a
                    // guess.
                    Some(Some(_)) if self.caps.body_pause && matches!(name, "PauseUnit" | "BlzPauseUnitEx") => {}
                    // FOUNDATION checkpoint 36: `ShowUnit` of a world body. The map pauses a body and
                    // hides it while a spell's animation owns it (`:54367`-`:54368`), and `ShowUnit` on
                    // a body is the same kind of write the pause above already accepts: the port holds
                    // no visibility state and no script site reads one back - no `IsUnitHidden`,
                    // `IsUnitDetected` or `IsUnitVisible` call exists in the script (pinned by
                    // `spell::tests::no_site_reads_a_units_visibility`) - so the call is accepted and
                    // stores nothing. What stays outside the model is the engine's own consequence of
                    // hiding (a hidden body is not seen, not selected and not attacked; every site
                    // that hides a body also kills or re-shows it).
                    Some(Some(_)) if self.caps.body_show && name == "ShowUnit" => {}
                    // FOUNDATION checkpoint 46: `KillUnit` of a **lane row**. common.j :16810,
                    // "Kills the unit": the unit's life becomes 0 and the death is its own - no
                    // killer, no bounty. The port's lane death route is exactly that write
                    // (`Effect::Life` 0 on a `Body::Lane`, which the caller's death handling picks
                    // up), so the model adds no number of its own. An army body and the stage keep
                    // refusing on the arm below: neither has a death route in the port.
                    Some(Some(_)) if self.caps.body_kill && name == "KillUnit" => {
                        let Some(w) = self.world(st, &target).map(|w| (w.body, w.key)) else {
                            return Err(VmError::Unsupported(format!("{name} of a world unit")));
                        };
                        // FOUNDATION checkpoint 49: an **army body** dies too (`Caps::army_kill`).
                        // common.j :16810 has one meaning for every unit it is handed, and the map's
                        // own `rTt` (:68517) and `nUF` (:61738) hand it the attacker that fired them
                        // - a player unit's sacrifice mechanic. The port's army body has no life of
                        // its own in this model, so the death is the unit leaving the army, which
                        // the caller's presentation applies (`Effect::Life` 0 on a `Body::Army`).
                        if matches!(w.0, Body::Army(_)) && !self.caps.army_kill {
                            return Err(VmError::Unsupported(format!("{name} of an army body")));
                        }
                        if !matches!(w.0, Body::Lane(_) | Body::Army(_)) {
                            return Err(VmError::Unsupported(format!("{name} of the stage body")));
                        }
                        if let Some(u) = st.unit_mut(&target) {
                            u.dead = true;
                        }
                        self.life_set.insert(w.1, 0.0);
                        self.effects.push(Effect::Life { target: w.0, value: 0.0 });
                    }
                    // A world body's other lifecycle calls stay unmodelled: a lane row's death is
                    // the episode's (`KillUnit` above takes it), an army body's and the stage's have
                    // no death route in the port, pausing one is a freeze the port does not model,
                    // and hiding one would take a simulated body out of the world.
                    Some(Some(_)) => return Err(VmError::Unsupported(format!("{name} of a world unit"))),
                    _ => {
                        if let Some(u) = st.unit_mut(&target) {
                            match name {
                                // common.j :16810: the dummy dies and its corpse stays, so
                                // `removed` is untouched; `IsUnitType(UNIT_TYPE_DEAD)` is the reader.
                                "KillUnit" => u.dead = true,
                                // common.j :16820: the dummy leaves the world, so a later order to
                                // it answers false (`WorldHost::order` reads `removed`).
                                "RemoveUnit" => u.removed = true,
                                // :17887 / :28729 / :16825: pause and hide. The port's dummy carries
                                // no buff, effect or visibility state and the script reads none of
                                // them back (no `IsUnitPaused`, no `IsUnitHidden`), so the write is
                                // recorded nowhere. Residual: common.j's "orders are stored when
                                // paused and fired on unpause" (:17882) has nothing to act on,
                                // because the port's dummy cast is instantaneous.
                                _ => {}
                            }
                        }
                    }
                }
                Value::Null
            }
            "GetUnitFlyHeight" if self.caps.fly_height => match st.unit(&arg(0)) {
                Some(u) if u.host_key.is_some() => return Err(VmError::Unsupported("GetUnitFlyHeight of a world unit".into())),
                Some(u) => Value::Real(u.fly_height),
                None => Value::Real(0.0),
            },
            "SetUnitFlyHeight" if self.caps.fly_height => {
                // common.j :17084's setter, which the pinned layer already accepts as presentation.
                // Carrying the value lets a script's own arc read back what it wrote.
                let target = arg(0);
                if st.unit(&target).is_some_and(|u| u.host_key.is_none()) {
                    let value = r(1);
                    if let Some(u) = st.unit_mut(&target) {
                        u.fly_height = value;
                    }
                }
                Value::Null
            }
            // The client's own camera view and a queued animation: nothing in the script reads any
            // of them back (see [`CP23_NATIVES`]).
            "CameraSetSourceNoise" | "CameraSetTargetNoise" | "CameraSetSourceNoiseEx" | "CameraSetTargetNoiseEx" | "QueueUnitAnimation"
                if self.caps.presentation =>
            {
                Value::Null
            }
            // FOUNDATION checkpoint 38: the floating-text family. common.j :15110
            // `CreateTextTag` makes the tag and :15124-:15224 are the writes the script makes to it
            // (text, point, unit, colour, velocity, visibility, suspend, permanence, age, lifespan,
            // fade point) with :15237 `DestroyTextTag` taking it away. Every one of them is the
            // client's own drawing: common.j declares no `GetTextTag*` reader at all, so the handle
            // is the whole of what a script can observe, and it is interned as an opaque one - the
            // shape checkpoint 23's camera and animation answers took.
            "CreateTextTag" if self.caps.text_tag => Value::Handle(st.alloc(HandleObj::Opaque("texttag".to_owned()))),
            "SetTextTagText" | "SetTextTagPos" | "SetTextTagPosUnit" | "SetTextTagColor" | "SetTextTagVelocity"
            | "SetTextTagVisibility" | "SetTextTagSuspended" | "SetTextTagPermanent" | "SetTextTagAge"
            | "SetTextTagLifespan" | "SetTextTagFadepoint" | "DestroyTextTag"
                if self.caps.text_tag =>
            {
                Value::Null
            }
            "AddSpecialEffectTarget" | "AddSpecialEffect" | "AddSpecialEffectLoc" => Value::Handle(st.alloc(HandleObj::Opaque(name.to_owned()))),
            "SetUnitAnimation" | "SetUnitAnimationByIndex" | "SetUnitFlyHeight" | "SetUnitScale" | "SetUnitVertexColor" | "SetUnitTimeScale" | "DestroyEffect" => {
                Value::Null
            }
            _ => return Err(VmError::Unsupported(name.to_owned())),
        })
    }
}
