//! [`MapData`]: the parsed map the episode runs on, its accessors, and the errors a bad
//! unpack raises.

use super::*;

/// All data the simulator reads from one unpack directory.
#[derive(Debug)]
pub struct MapData {
    pub script: String,
    pub entries: Vec<UnitEntry>,
    pub(crate) entry_index: BTreeMap<String, usize>,
    pub units: UnitFields,
    pub base: BaseUnits,
    pub(crate) missing: Mutex<MissingWeaponFields>,
    pub upgrades: UpgradeTable,
    pub hits: BTreeMap<String, Vec<DataHit>>,
    /// FOUNDATION checkpoint 51: the engine damage abilities an army body carries in its own `uabi`
    /// list ([`build_army_abilities`]) - `Aliq`'s liquid fire and `Aspo`'s slow poison on this map.
    /// The autonomous combat model lands them on the body the carrier struck; `compat` never reads
    /// them, so the golden replay is untouched.
    pub army_abilities: BTreeMap<String, Vec<ArmyAbilityHit>>,
    /// FOUNDATION checkpoint 57: the **order-only actives** an army body's `uabi` list carries
    /// ([`ArmyKits::build`]), each with the row's own damage, cooldown, range and `atar`. The episode
    /// serves a `cast:<uid>` order against this table; `compat` never reads it.
    pub army_actives: BTreeMap<String, Vec<ArmyActive>>,
    /// FOUNDATION checkpoint 57: the `Apxf` rows an army body fires **by itself** every `acdn`
    /// (`engine-external:phoenix-fire`), base-then-row for a data row that leaves `aare`/`acdn` alone.
    pub army_phoenix: BTreeMap<String, Vec<ArmyPhoenix>>,
    /// FOUNDATION checkpoint 57: the `AIfb` rows an army body carries - the orb's flat attack bonus
    /// and the radius its splash covers (`engine-external:orb-of-fire`).
    pub army_orb_fires: BTreeMap<String, Vec<ArmyOrbFire>>,
    /// FOUNDATION checkpoint 57: the `Atdg` rows an army body carries - `Tdg1` a second inside
    /// `aare`, building-only (`engine-external:tornado-damage`).
    pub army_tornadoes: BTreeMap<String, Vec<ArmyTornado>>,
    pub auras: BTreeMap<String, Vec<DataAura>>,
    pub multis: BTreeMap<String, (i64, f64)>,
    /// `AOae` / `ACac` rows an army unit carries (`units[raw].uabi`), with the ability id and its
    /// radius. The autonomous combat model reads these; the compat armour sum never does.
    pub aura_extents: BTreeMap<String, Vec<(String, DataAuraExtent, f64)>>,
    /// Every `AOae` / `ACac` ability row of `war3map.w3a`, so the One Piece grants are read from the
    /// table instead of restating magnitudes in code.
    pub aura_ext_rows: BTreeMap<String, (DataAuraExtent, f64)>,
    /// Per-level `AOae` / `ACac` rows (`index 0` = level 1) for multi-level auras (`A0NL`, `A0Q1`,
    /// `A1CU`, `A0S1`, etc.).
    pub aura_ext_levels: BTreeMap<String, Vec<(DataAuraExtent, f64)>>,
    /// Every friendly `AHab` (mana/s) and `AUau` (flat HP/s) regeneration aura by ability id.
    pub regen_aura_rows: BTreeMap<String, DataRegenAura>,
    /// Friendly `AHab` / `AUau` regeneration auras carried by each unit rawcode (`war3map.w3u` `uabi`).
    pub unit_regen_auras: BTreeMap<String, Vec<(String, DataRegenAura)>>,
    /// Every Blink ability id (`original == "AEbl"` or `"AEbl"`), used by `hidden:ghosts` (`B008`).
    pub blink_abilities: BTreeSet<String>,
    pub skills: BTreeMap<String, ProcSkill>,
    /// `traits.handlers()`: the map's 60 `Kdt(12)` trait-use rows (`traits.py` TRAIT_HANDLERS).
    pub traits: TraitBook,
    /// `episode.recipes()`, in the map's script order (not rawcode order).
    pub recipes: Vec<(String, Recipe)>,
    /// `episode.gated_recipes()`: the `SKPT`/`RMAX`/`ITEM` recipes that can actually craft. Kept out
    /// of [`Self::recipes`] so the compat recipe list is untouched; offered only under
    /// `control_mode == "policy"`.
    pub gated_recipes: Vec<(String, Recipe)>,
    pub recipe_charges: BTreeMap<String, i64>,
    pub recipe_ifct: BTreeMap<String, i64>,
    /// `acas@1` cast time per recipe ability (`fusion::recipe_cast_times`). Read-only surface: the
    /// episode has no cast-time budget, so nothing charges it.
    pub recipe_cast_times: BTreeMap<String, f64>,
    pub round_ids: BTreeMap<u32, String>,
    pub boss_ids: BTreeMap<u32, String>,
    pub researchable: Vec<String>,
    /// `oO[0..42]` (lCF reroll result table, :13486-:13527).
    pub oo: Vec<String>,
    /// `wv[0..13]` in index order (isekai units, :13678-:13691).
    pub h0aw_pool: Vec<String>,
    pub(crate) pools: Mutex<BTreeMap<String, Vec<String>>>,
    /// `war3mapMisc.txt` gameplay constants over the engine defaults (FOUNDATION checkpoint 11,
    /// `crate::misc`). Read by the autonomous profile only; compat keeps the oracle's stock constants.
    pub misc: crate::misc::GameplayConstants,
    /// FOUNDATION checkpoint 37: the `Idef` ladder of every `AId1` armour row a lane row can carry,
    /// by rawcode - `A04M` (0, -1, ... -75 over 76 levels), `A04N` (0, -3, ... -30 over 11),
    /// `A04O` (0, -70, ... -115 over 11) and `A04P` (0, -1, ... -40 over 41). Each row's level is the
    /// number of stacks a script helper has put on the body, and its armour at that level is
    /// `Idef@level`; [`Self::ladder_armor`] is the one reader.
    pub armor_ladders: BTreeMap<i32, Vec<f64>>,
    /// FOUNDATION checkpoint 37: `A04R`'s `isr2` ladder (0, -0.01, ... -0.25 over 26 levels) - the
    /// `AIsr` ``Runed Bracers'' row `oUt` (`:8094`) stacks, a **magic** damage-taken multiplier.
    pub a04r_isr2: Vec<f64>,
    /// FOUNDATION checkpoint 29: the ability rows a dispatch may level on a world body, with the
    /// `alev` each one declares in `war3map.w3a` - `A04M` 76, `A04N` 11, `A04O` 11, `A04P` 41,
    /// `A04Q` 41, `A04R` 26, `A11S` 46. It is the clamp `SetUnitAbilityLevel` applies, so every host
    /// builds its `max_level` from it ([`Self::body_ability_levels`]).
    pub(crate) body_ability_levels: BTreeMap<i32, i32>,
    /// FOUNDATION checkpoint 32: dummy types a handler may place even though their kit carries an
    /// **order-only** active the port does not model (`crate::spell::ORDER_ONLY_BASES`): type -> the
    /// rows, at level 1 ([`spell_order_only_kits`]).
    pub order_only_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: the order string of each [`crate::spell::ORDER_ONLY_BASES`] row the
    /// map defines, by ability id ([`spell_order_only_rows`]).
    pub order_only_rows: BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 34: dummy types whose kit carries only stat-free `AId1` rows
    /// ([`spell_noop_kits`]): type -> the rows, at level 1.
    pub noop_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 44: script dummy types whose payload is their own auto-attack
    /// ([`spell_armed_dummies`]): type -> its weapon row (resolved through the `w3u` parent chain),
    /// its `Isx1` attack-speed fraction, and the rows beside it the port models.
    pub armed: BTreeMap<i32, crate::spell::ArmedDummy>,

    /// `war3map.w3a` `A11Z` `adur@1` (300): the `B07S` berserk duration. FOUNDATION checkpoint 14-D.
    pub a11z_duration: f64,
    /// `war3map.w3a` `A0VF` `adur@1` (500): the `firebolt` stun on a non-hero body.
    pub a0vf_stun: f64,
    /// FOUNDATION checkpoint 17: every `war3map.w3a` ability on a castable base
    /// (`crate::spell::CastKind`), by id, for the spell layer's dummy casts.
    pub casts: BTreeMap<i32, crate::spell::CastSpec>,
    /// FOUNDATION checkpoint 27: every `war3map.w3a` `AEme` row by id (`spell_morphs`): the two
    /// units a `metamorphosis` cast swaps between and its duration/cost.
    pub morphs: BTreeMap<i32, crate::spell::MorphSpec>,
    /// FOUNDATION checkpoint 27: the own `uabi` of each morph form type, at level 1
    /// (`spell_morph_forms`).
    pub forms: BTreeMap<i32, BTreeMap<i32, i32>>,
    /// FOUNDATION checkpoint 31: every `war3map.w3a` `Absk` row by id (`spell_berserks`): the
    /// fields a body's `berserk` cast needs.
    pub berserks: BTreeMap<i32, crate::spell::BerserkSpec>,
    /// FOUNDATION checkpoint 47: every `war3map.w3a` `AHbh` row by id (`spell_bashes`): the four
    /// numbers a carrier's own swing rolls.
    pub bashes: BTreeMap<i32, crate::spell::BashSpec>,
    /// FOUNDATION checkpoint 50: every `war3map.w3a` `AIcb` row by id (`spell_orbs`): the swing's
    /// bonus damage and the armour penalty the struck body keeps for the row's duration.
    pub orbs: BTreeMap<i32, crate::spell::OrbSpec>,
    /// FOUNDATION checkpoint 47: every `war3map.w3a` `Apxf` row by id (`spell_phoenix_fires`): the
    /// self-fired bolt's numbers.
    pub phoenix_fires: BTreeMap<i32, crate::spell::PhoenixFireSpec>,
    /// FOUNDATION checkpoint 31: the `AOae` rows that may sit on a script dummy as an aura
    /// (`spell_dummy_auras`): an enemy movement slow, by id.
    pub dummy_auras: BTreeMap<i32, crate::spell::AuraSpec>,
    /// FOUNDATION checkpoint 52: the `AOae` rows whose only payload is an attack-speed gain on the
    /// carrier itself (`spell_self_auras`): row -> `Oae2` per level.
    pub self_auras: BTreeMap<i32, Vec<f32>>,
    /// FOUNDATION checkpoint 52: every `war3map.w3a` row that is **stat-free** (`spell_noop_rows`):
    /// a base `AId1` row whose every level writes `Idef` 0. A kit that carries one beside an active
    /// is placed, the reading checkpoint 40 gave it in the order-only table.
    pub noop_rows: BTreeSet<i32>,
    /// The map's own walk grid (`war3map.wpm` over the `war3map.w3e` origin, `crate::pathing`), or
    /// `None` when either member file cannot be read. Routed walks read it; a missing grid leaves
    /// every walk on the straight legs it had before, so a partial unpack still runs.
    pub pathing: Option<crate::pathing::PathGrid>,
    /// Precomputed static walk distance from `LANE_HOLD` to `STORY_OC_CENTER` (`2,922.3465` on the
    /// loaded `war3map.wpm` grid, or the `2,766.5160` chord fallback), avoiding repeated grid A*
    /// searches inside `story_walk_seconds` / `stage_armor`.
    pub story_walk_distance: f64,
    /// Precomputed static per-unit spell metadata (`uabi`, `ClassSet`, life/mana pools, speed,
    /// acquire range, and prop window), avoiding per-tick `w3u` field scans and heap clones.
    pub spell_static: std::collections::HashMap<String, SpellUnitStatic>,
}

/// Precomputed static spell-layer properties for one unit rawcode from `war3map.w3u`.
#[derive(Debug, Clone)]
pub struct SpellUnitStatic {
    pub classes_base: crate::spell::ClassSet,
    pub classes_hero: crate::spell::ClassSet,
    pub classes_sapper: crate::spell::ClassSet,
    pub uabi: BTreeMap<i32, i32>,
    pub uabi_arc: crate::jass_vm::AbilityMap,
    pub life_row: Option<(f64, f64)>,
    pub mana: Option<(f64, f64, f64)>,
    pub umvs_f64: Option<f64>,
    pub move_speed: Option<f32>,
    pub acquire_range: Option<f32>,
    pub prop_window_rad: Option<f32>,
    pub prop_window_deg: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EpisodeError {
    #[error("map data is unavailable: {0}")]
    MapUnavailable(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("unknown unit rawcode {0:?}")]
    UnknownUnit(String),
    #[error("w3u parse failed: {0}")]
    Units(String),
    #[error("upgrade table failed: {0}")]
    Upgrades(String),
    #[error("fusion table failed: {0}")]
    Fusion(String),
    #[error("malformed map script: {0}")]
    Script(String),
    #[error("unit construction failed: {0}")]
    Unit(String),
}

impl MapData {
    /// Load every table from one unpack directory.
    pub fn load(unpack: &Path) -> Result<Self, EpisodeError> {
        let script = crate::unpack::load_script(unpack)
            .map_err(|error| EpisodeError::Io(error.to_string()))?;
        let wts =
            crate::unpack::load_wts(unpack).map_err(|error| EpisodeError::Io(error.to_string()))?;
        let w3u = std::fs::read(unpack.join("war3map.w3u"))
            .map_err(|error| EpisodeError::Io(error.to_string()))?;
        let w3q = std::fs::read(unpack.join("war3map.w3q"))
            .map_err(|error| EpisodeError::Io(error.to_string()))?;
        let w3a = std::fs::read(unpack.join("war3map.w3a"))
            .map_err(|error| EpisodeError::Io(error.to_string()))?;
        let entries = read_unit_entries(&w3u).map_err(|e| EpisodeError::Units(e.to_string()))?;
        let units =
            read_unit_fields_python_compat(&w3u).map_err(|e| EpisodeError::Units(e.to_string()))?;
        let upgrades = UpgradeTable::load(&w3q, &units, &script, &wts)
            .map_err(|e| EpisodeError::Upgrades(e.to_string()))?;

        let mut entry_index = BTreeMap::new();
        for (index, entry) in entries.iter().enumerate() {
            entry_index.insert(entry.new_id.clone(), index);
        }

        let abilities = parse_w3a(&w3a).map_err(|e| EpisodeError::Units(e.to_string()))?;
        let (hits, auras, extents, multis) = build_data_skills(&units, &abilities);
        let army_abilities = build_army_abilities(&units, &abilities);
        let army_kits = ArmyKits::build(&units, &abilities);
        let mut aura_ext_rows = BTreeMap::new();
        let mut aura_ext_levels = BTreeMap::new();
        let mut regen_aura_rows = BTreeMap::new();
        let mut blink_abilities = BTreeSet::new();
        blink_abilities.insert("AEbl".to_owned());
        for (ability, (original, _)) in &abilities {
            if original == "AEbl" || ability == "AEbl" {
                blink_abilities.insert(ability.clone());
            }
            if original == "AOae" || original == "ACac" {
                if let Some(row) = data_aura_ext(&abilities, ability) {
                    aura_ext_rows.insert(ability.clone(), row);
                }
                if let Some(levels) = data_aura_ext_levels(&abilities, ability) {
                    aura_ext_levels.insert(ability.clone(), levels);
                }
            } else if original == "AHab" || original == "AUau" {
                if let Some(row) = data_regen_aura(&abilities, ability) {
                    regen_aura_rows.insert(ability.clone(), row);
                }
            }
        }
        let unit_regen_auras = build_unit_regen_auras(&units, &abilities);
        let traits = TraitBook::from_entries(&script, &entries);
        // FOUNDATION checkpoint 37: every `AId1` armour ladder a lane row can carry, plus `A04R`'s
        // `isr2` magic-taken ladder. Same shape as the `A04M` table checkpoint 12 built, one reader
        // ([`Self::ladder_armor`]).
        let ladder = |ability: &str, field: &str| -> Vec<f64> {
            abilities
                .get(ability)
                .map(|(_, fields)| {
                    (1..)
                        .map_while(|level| fields.get(&(field.to_owned(), level)).and_then(AbilValue::as_f64))
                        .collect()
                })
                .unwrap_or_default()
        };
        let armor_ladders: BTreeMap<i32, Vec<f64>> = [
            crate::spell::A04M,
            crate::spell::A04N,
            crate::spell::A04O,
            crate::spell::A04P,
            crate::spell::A11P,
        ]
        .into_iter()
        .map(|id| (id, ladder(&crate::spell::rawcode(id), "Idef")))
        .collect();
        let a04r_isr2 = ladder("A04R", "isr2");
        let level_one = |ability: &str, field: &str| {
            abilities
                .get(ability)
                .and_then(|(_, fields)| fields.get(&(field.to_owned(), 1)))
                .and_then(AbilValue::as_f64)
                .unwrap_or(0.0)
        };
        let a11z_duration = level_one("A11Z", "adur");
        let a0vf_stun = level_one("A0VF", "adur");
        // FOUNDATION checkpoint 29: the `alev` of each row a handler may level on a world body.
        // FOUNDATION checkpoint 30 adds the four rows the hero handlers write (`A0V2`, `A0V3`,
        // `A0V9`, `A0A1`) and `A0V8`, the row `IncUnitAbilityLevel` raises and both handlers read.
        // A row whose `war3map.w3a` row leaves `alev` alone carries its base's level count; every
        // one of the five bases is single-level (`Abrf`/`Aimp` excepted: `A0V8` is `Aimp` `alev` 2)
        // but the row's own `alev` is what the map ships, so 1 is only the fallback.
        let mut body_ability_levels = BTreeMap::new();
        for (raw, id) in [
            ("A04M", crate::spell::A04M),
            ("A04N", crate::spell::A04N),
            ("A04O", crate::spell::A04O),
            ("A04P", crate::spell::A04P),
            ("A11P", crate::spell::A11P),
            ("A04R", crate::spell::A04R),
            ("A11S", crate::spell::A11S),
            ("A04Q", crate::spell::A04Q),
            ("A0V2", crate::spell::A0V2),
            ("A0V3", crate::spell::A0V3),
            ("A0V8", crate::spell::A0V8),
            ("A0V9", crate::spell::A0V9),
            ("A0A1", crate::spell::A0A1),
        ] {
            let levels = abilities.get(raw).and_then(|(_, fields)| fields.get(&("alev".to_owned(), 0))).and_then(AbilValue::as_f64);
            if let Some(levels) = levels {
                body_ability_levels.insert(id, levels.max(1.0) as i32);
            }
        }
        let casts = spell_casts(&abilities);
        let morphs = spell_morphs(&abilities);
        let forms = spell_morph_forms(&units, &morphs);
        let berserks = spell_berserks(&abilities);
        // FOUNDATION checkpoint 47: the two passive bases the census's remaining walls name.
        let bashes = spell_bashes(&abilities);
        let orbs = spell_orbs(&abilities);
        let phoenix_fires = spell_phoenix_fires(&abilities);
        let dummy_auras = spell_dummy_auras(&abilities);
        // FOUNDATION checkpoint 52: the self-only attack-speed aura rows a carrier's own swing reads.
        let self_auras = spell_self_auras(&abilities);
        let noop_rows = spell_noop_rows(&abilities);
        // FOUNDATION checkpoint 32: the order-only kit table needs the parent of each type, which
        // is the w3u entry's original rawcode (the same lookup `MapData::parent` does).
        let parent_of = |raw: &str| entry_index.get(raw).and_then(|index| entries.get(*index)).map(|entry| entry.original.clone());
        let order_only_kits = spell_order_only_kits(&units, &abilities, &casts, &dummy_auras, &parent_of);
        let order_only_rows = spell_order_only_rows(&abilities);
        let noop_kits = spell_noop_kits(&units, &abilities, &parent_of);
        // FOUNDATION checkpoint 44: the armed dummies. The weapon each one fights with is resolved
        // through its `w3u` parent chain, the reading the lane bodies take since checkpoint 43, so
        // the table is built here where the entry table and the base rows are both in hand.
        let base = BaseUnits::builtin();
        let weapon_of = |raw: &str| -> Option<(i64, i64, i64, f64, f64)> {
            let index = *entry_index.get(raw)?;
            let mut missing = MissingWeaponFields::default();
            let attacker = crate::unit::Attacker::from_entry(raw, &entries[index], &base, crate::unit::WeaponPolicy::ParentChain, &mut missing).ok()?;
            Some((attacker.dmg, attacker.dice, attacker.sides, attacker.cd, attacker.rng))
        };
        let armed = spell_armed_dummies(&units, &abilities, &dummy_auras, &self_auras, &bashes, &orbs, &morphs, &mut |raw: &str| weapon_of(raw), &|raw: &str| {
            // The type's own `uacq`, else its parent's weapon row (`hrif` 600), the same chain
            // [`Self::spell_acquire_range`] reads once `self` exists.
            match units.get(raw).and_then(|f| f.get("uacq")) {
                Some(FieldValue::Int(v)) => Some(*v as f32),
                Some(FieldValue::Float(v)) => Some(*v),
                Some(_) => None,
                None => entry_index
                    .get(raw)
                    .and_then(|index| entries.get(*index))
                    .and_then(|entry| crate::unit::BASE_WEAPON_ROWS.iter().find(|(base, _)| *base == entry.original))
                    .and_then(|(_, row)| row.acquire)
                    .map(|value| value as f32),
            }
        }, &|raw: &str| {
            // Checkpoint 56: the weapon's `targs1`, which only the base row states - a `w3u` row
            // has no targets-allowed field. A type whose parent is outside the sixteen base rows
            // has no list the port can state, so the answer is `None` and the type stays out.
            let parent = entry_index.get(raw).and_then(|index| entries.get(*index)).map(|entry| entry.original.as_str())?;
            crate::unit::base_weapon_targets(parent)
        });

        let mut skills = BTreeMap::new();
        for (unit, row) in SKILL_ROWS {
            skills.insert(
                (*unit).to_owned(),
                ProcSkill {
                    unit: (*unit).to_owned(),
                    chance: row.chance,
                    damage: row.damage,
                    radius: row.radius,
                    spell: row.spell,
                    secondary: row.secondary,
                    lo: row.lo,
                    hi: row.hi,
                    flat: row.flat,
                    roll_once: row.roll_once,
                    damage_type: row.damage_type.map(str::to_owned),
                    secondary_type: row.secondary_type.map(str::to_owned),
                    attack: row.attack.map(str::to_owned),
                    secondary_attack: row.secondary_attack.map(str::to_owned),
                    flat_attack: row.flat_attack.map(str::to_owned),
                    boss_pct: row.boss_pct,
                },
            );
        }

        let parsed = parse_recipes(&script).map_err(|e| EpisodeError::Fusion(e.to_string()))?;
        let order = recipe_script_order(&script)?;
        let mut recipes = Vec::new();
        let mut gated_recipes = Vec::new();
        for ability in order {
            let Some(recipe) = parsed.get(&ability) else {
                continue;
            };
            if usable(recipe) {
                let (units_needed, _gold, _wood) = needs(recipe, 0);
                if units_needed.is_empty()
                    || !recipe
                        .results
                        .iter()
                        .all(|(raw, _)| units.contains_key(raw.as_str()))
                {
                    continue;
                }
                recipes.push((ability, recipe.clone()));
            } else if is_gated_recipe(recipe, |raw| units.contains_key(raw)) {
                gated_recipes.push((ability, recipe.clone()));
            }
        }
        // Exposed only: no episode clock charges this (see the field's comment). The episode's local
        // `parse_w3a` is the `AbilTable` shape `build_data_skills` needs, so read the shared
        // `ObjectTable` here through the fusion helper.
        let cast_times = crate::fusion::parse_recipe_cast_times(&w3a, &parsed)
            .map_err(|e| EpisodeError::Units(e.to_string()))?;
        let recipe_charges = recipes
            .iter()
            .map(|(ability, recipe)| (ability.clone(), charge_need(recipe)))
            .collect();
        let recipe_ifct = recipes
            .iter()
            .map(|(ability, recipe)| (ability.clone(), ifct_rows(recipe)))
            .collect();

        let round_ids = read_id_map(&script, "set mv[")?;
        let boss_ids = read_id_map(&script, "set hp[")?;

        let oo = read_indexed_rawcodes(&script, "set oO[")?;
        let h0aw_pool = read_indexed_rawcodes(&script, "set wv[")?;

        let mut researchable: Vec<String> = upgrades
            .researchers
            .iter()
            .filter(|(unit, sources)| {
                (sources.iter().any(|s| s == "h06Q" || s == "h06R"))
                    && upgrades.ratx.contains_key(unit.as_str())
            })
            .map(|(unit, _)| unit.clone())
            .collect();
        researchable.sort();

        let pathing = crate::pathing::PathGrid::load(unpack).ok();
        let story_walk_distance = pathing
            .as_ref()
            .map_or_else(crate::story::story_route_walk, crate::story::story_route_walk_on);
        let mut data = Self {
            script,
            entries,
            entry_index,
            units,
            base: BaseUnits::builtin(),
            missing: Mutex::new(MissingWeaponFields::default()),
            upgrades,
            hits,
            army_abilities,
            army_actives: army_kits.actives,
            army_phoenix: army_kits.phoenix,
            army_orb_fires: army_kits.orbs,
            army_tornadoes: army_kits.tornadoes,
            auras,
            aura_extents: extents,
            aura_ext_rows,
            aura_ext_levels,
            regen_aura_rows,
            unit_regen_auras,
            blink_abilities,
            multis,
            skills,
            traits,
            recipes,
            gated_recipes,
            recipe_charges,
            recipe_ifct,
            recipe_cast_times: cast_times,
            round_ids,
            boss_ids,
            researchable,
            oo,
            h0aw_pool,
            pools: Mutex::new(BTreeMap::new()),
            misc: crate::misc::GameplayConstants::load(unpack),
            armor_ladders,
            a04r_isr2,
            body_ability_levels,
            a11z_duration,
            a0vf_stun,
            casts,
            morphs,
            forms,
            berserks,
            bashes,
            orbs,
            phoenix_fires,
            dummy_auras,
            order_only_kits,
            noop_kits,
            armed,
            order_only_rows,
            pathing,
            story_walk_distance,
            spell_static: std::collections::HashMap::new(),
            self_auras,
            noop_rows,
        };
        data.populate_spell_static();
        Ok(data)
    }

    pub(crate) fn from_disk() -> Result<Self, EpisodeError> {
        let unpack = find_unpack_dir().ok_or_else(|| {
            EpisodeError::MapUnavailable("waves/ordr-2331-rules/unpack".to_owned())
        })?;
        Self::load(&unpack)
    }

    /// Process-wide map tables, loaded once.
    pub fn global() -> Result<&'static MapData, EpisodeError> {
        static DATA: OnceLock<Result<MapData, EpisodeError>> = OnceLock::new();
        match DATA.get_or_init(Self::from_disk) {
            Ok(data) => Ok(data),
            Err(error) => Err(error.clone()),
        }
    }

    /// The map's own walk grid, when `war3map.wpm` and `war3map.w3e` both parsed.
    pub fn pathing(&self) -> Option<&crate::pathing::PathGrid> {
        self.pathing.as_ref()
    }

    /// Whether unit rawcode `raw` has an enabled weapon in object data (`uaen != 0`, positive
    /// weapon range and damage under `ParentChain`), independent of synthetic fixture `unit.rng`
    /// overrides. Excludes unarmed helpers (`h06G`, `h05P` if unarmed, `h08A`, `h0BR`, etc.).
    pub fn unit_is_armed(&self, raw: &str) -> bool {
        let attacks_off = match self.field(raw, "uaen") {
            Some(FieldValue::Int(0)) => true,
            Some(FieldValue::Int(_)) => false,
            _ => self.parent(raw).is_some_and(|p| UNARMED_PARENTS.contains(&p)),
        };
        if attacks_off {
            return false;
        }
        self.make_attacker_with(raw, WeaponPolicy::ParentChain)
            .is_ok_and(|a| a.rng > 0.0 && (a.dmg > 0 || (a.dice > 0 && a.sides > 0)))
    }

    /// `episode.make_attacker(raw)` under the frozen oracle's weapon policy.
    ///
    /// This is the compat reading: an absent `ua1b`/`ua1r` keeps the `UA1B_MISSING`/`UA1R_MISSING`
    /// sentinel, exactly as the frozen golden recorded it. A run on the live simulator resolves
    /// those fields through the unit's `w3u` parent instead ([`Self::make_attacker_with`],
    /// [`WeaponPolicy::ParentChain`]), which is what the engine does; `EpisodeState::make_unit`
    /// picks between the two by profile.
    pub fn make_attacker(&self, raw: &str) -> Result<Attacker, EpisodeError> {
        self.make_attacker_with(raw, WeaponPolicy::PythonCompat)
    }

    /// `episode.make_attacker(raw)` under an explicit weapon policy.
    pub fn make_attacker_with(
        &self,
        raw: &str,
        policy: WeaponPolicy,
    ) -> Result<Attacker, EpisodeError> {
        let index = *self
            .entry_index
            .get(raw)
            .ok_or_else(|| EpisodeError::UnknownUnit(raw.to_owned()))?;
        let entry = &self.entries[index];
        let mut local_missing = MissingWeaponFields::default();
        let mut attacker =
            Attacker::from_entry(raw, entry, &self.base, policy, &mut local_missing)
                .map_err(|e| EpisodeError::Unit(e.to_string()))?;
        if !local_missing.is_empty() {
            self.missing
                .lock()
                .expect("missing registry")
                .merge(local_missing);
        }
        attacker.hero = self.hero_stats(raw);
        Ok(attacker)
    }

    /// Level-1 hero state for `raw` (FOUNDATION checkpoint 11): `None` unless the rawcode is a
    /// hero id. Attributes come from the map's `ustr`/`uagi`/`uint`, `ustp`/`uagp`/`uinp`, `upra`,
    /// else the parent's `UnitBalance.slk` row ([`crate::unit::BASE_HERO_ROWS`]), else 0.
    pub fn hero_stats(&self, raw: &str) -> Option<crate::hero::HeroStats> {
        if !crate::hero::is_hero_id(raw) {
            return None;
        }
        let parent = self.parent(raw).and_then(|parent| {
            crate::unit::BASE_HERO_ROWS
                .iter()
                .find(|(base, _, _, _)| *base == parent)
        });
        let pick = |field: &str, index: usize, gain: bool| -> f64 {
            if self.field(raw, field).is_some() {
                return self.real_or(raw, field, 0.0);
            }
            parent.map_or(0.0, |(_, start, plus, _)| {
                if gain {
                    plus[index]
                } else {
                    start[index]
                }
            })
        };
        let start = [pick("ustr", 0, false), pick("uagi", 1, false), pick("uint", 2, false)];
        let gain = [pick("ustp", 0, true), pick("uagp", 1, true), pick("uinp", 2, true)];
        let own = self.text(raw, "upra");
        let primary = if own.is_empty() {
            parent.and_then(|(_, _, _, primary)| crate::hero::Primary::from_upra(primary))
        } else {
            crate::hero::Primary::from_upra(&own)
        };
        Some(crate::hero::HeroStats::new(start, gain, primary))
    }

    /// Weapon faults recorded while building attackers.
    pub fn missing_weapon_fields(&self) -> MissingWeaponFields {
        self.missing.lock().expect("missing registry").clone()
    }

    /// One raw field from the compat w3u table.
    pub fn field<'a>(&'a self, raw: &str, field: &str) -> Option<&'a FieldValue> {
        self.units.get(raw)?.get(field)
    }

    /// `float(f.get(field) or default)`.
    pub fn real_or(&self, raw: &str, field: &str, default: f64) -> f64 {
        match self.field(raw, field) {
            Some(FieldValue::Int(value)) if *value != 0 => f64::from(*value),
            Some(FieldValue::Float(value)) if *value != 0.0 => f64::from(*value),
            _ => default,
        }
    }

    /// `int(f.get(field) or default)`.
    pub fn int_or(&self, raw: &str, field: &str, default: i64) -> i64 {
        match self.field(raw, field) {
            Some(FieldValue::Int(value)) if *value != 0 => i64::from(*value),
            Some(FieldValue::Float(value)) if *value != 0.0 => *value as i64,
            _ => default,
        }
    }

    /// The engine attack type of `raw`'s first weapon: the map's own `ua1t` override, else the
    /// `w3u` parent's base `atkType1` ([`crate::unit::BASE_ATTACK_TYPE_ROWS`]). FOUNDATION
    /// 2026-11-15: the story hit read `ua1t` alone, so the 91 `hrif` children without an override
    /// were classed as "other" instead of "pierce".
    pub fn attack_type(&self, raw: &str) -> String {
        let own = self.text(raw, "ua1t");
        if !own.is_empty() {
            return own;
        }
        self.entry_index
            .get(raw)
            .and_then(|index| self.entries.get(*index))
            .and_then(|entry| crate::unit::base_attack_type(&entry.original))
            .map(str::to_owned)
            .unwrap_or_default()
    }

    /// The `w3u` parent (`original`) of `raw`.
    pub fn parent(&self, raw: &str) -> Option<&str> {
        self.entry_index
            .get(raw)
            .and_then(|index| self.entries.get(*index))
            .map(|entry| entry.original.as_str())
    }

    /// Whether `raw` is classified `mechanical` (`war3map.w3u` `utyp`). The map's lane parents
    /// (`ushd` "undead", `ogru`/`otbk`/`nfgo`/`hrif`/`hfoo` "_") carry no `mechanical` in CASC
    /// 3.0.1.24371 `Units/UnitBalance.slk` `type` (all three layers), so only the map's own `utyp`
    /// can set it. FOUNDATION checkpoint 14-D (`Awfb` targets `organic`).
    pub fn is_mechanical(&self, raw: &str) -> bool {
        self.text(raw, "utyp")
            .split(',')
            .any(|flag| flag.trim() == "mechanical")
    }

    /// The engine defence type of `raw`: the map's own `udty`, else the parent's base `defType`
    /// ([`crate::unit::BASE_DEFENSE_ROWS`]). FOUNDATION checkpoint 11.
    pub fn defense_kind(&self, raw: &str) -> Option<crate::misc::DefenseKind> {
        let own = self.text(raw, "udty");
        if !own.is_empty() {
            return crate::misc::DefenseKind::from_udty(&own);
        }
        let parent = self.parent(raw)?;
        crate::misc::DefenseKind::from_udty(crate::unit::base_defense(parent)?.0)
    }

    /// [`Self::attack_type`] as a [`crate::misc::AttackKind`].
    pub fn attack_kind(&self, raw: &str) -> Option<crate::misc::AttackKind> {
        crate::misc::AttackKind::from_ua1t(&self.attack_type(raw))
    }

    /// `DamageBonus<attack of attacker>[defence of target]` from the gameplay constants; 1.0 when
    /// either side is unresolved (a unit the map does not define).
    pub fn type_multiplier(&self, attacker: &str, target: &str) -> f64 {
        self.type_multiplier_kind(self.attack_kind(attacker), target)
    }

    /// [`Self::type_multiplier`] with the attack type named directly, for a damage site whose map
    /// call site states its `ATTACK_TYPE_*` constant instead of inheriting the attacker's `ua1t`
    /// (`UnitDamageTarget`/`UnitDamagePointLoc` always name one). A target whose `udty` does not
    /// resolve, or no attack type at all, keeps the factor 1.0.
    pub fn type_multiplier_kind(&self, attack: Option<crate::misc::AttackKind>, target: &str) -> f64 {
        match (attack, self.defense_kind(target)) {
            (Some(attack), Some(defense)) => self.misc.damage_bonus(attack, defense),
            _ => 1.0,
        }
    }

    /// FOUNDATION checkpoint 15: the map spell layer (`crate::spell`), built once per process.
    /// A dummy type is inert when its own `uabi` lists nothing but `Aloc`; a type that leaves
    /// `uabi` to its parent is not inert (its base abilities are not modelled).
    pub fn spell_layer(&self) -> Result<&'static crate::spell::SpellLayer, String> {
        crate::spell::layer(
            &self.script,
            &|raw: &str| self.spell_inert(raw),
            &|| crate::spell::LayerTables {
                casts: self.casts.clone(),
                dummy_kits: self.spell_dummy_kits(),
                morphs: self.morphs.clone(),
                forms: self.forms.clone(),
                body_ability_levels: self.body_ability_levels.clone(),
                berserks: self.berserks.clone(),
                bashes: self.bashes.clone(),
                orbs: self.orbs.clone(),
                phoenix_fires: self.phoenix_fires.clone(),
                auras: self.dummy_auras.clone(),
                self_auras: self.self_auras.clone(),
                collisions: self.spell_collisions(),
                speeds: self.spell_speeds(),
                order_only_kits: self.spell_order_only_kits(),
                noop_kits: self.spell_noop_kits(),
                armed: self.armed.clone(),
                order_only_rows: self.spell_order_only_rows(),
                upgrades: self.spell_upgrades(),
            },
        )
    }

    /// FOUNDATION checkpoint 17: dummy types that keep attacks off as [`Self::spell_inert`] does
    /// and whose own `uabi` is castable abilities (`crate::spell::CastKind`, e.g. `e03V` with
    /// `A0AR` `Awfb`) plus only `Aloc`/`Avul`/`Amrf`: type -> the castable abilities. FOUNDATION
    /// checkpoint 31: an admitted dummy aura row ([`Self::spell_dummy_auras`]) is a third kind of
    /// kit entry - `e03Y` (`A045`), `e00K` (`A089`) and `e03U` (`A0J0`) are units that carry nothing
    /// but an enemy movement slow, so a `CreateUnit` of one is a placed aura and nothing else.
    pub fn spell_dummy_kits(&self) -> BTreeMap<i32, Vec<i32>> {
        use crate::spell::type_id;
        let mut out = BTreeMap::new();
        for raw in self.units.keys() {
            if self.field(raw, "uabi").is_none() {
                continue;
            }
            let attacks_off = match self.parent(raw) {
                Some(p) if UNARMED_PARENTS.contains(&p) => matches!(self.field(raw, "uaen"), None | Some(FieldValue::Int(0))),
                Some(_) => matches!(self.field(raw, "uaen"), Some(FieldValue::Int(0))),
                None => false,
            };
            if !attacks_off {
                continue;
            }
            let mut kit = Vec::new();
            let mut ok = true;
            for ability in self.text(raw, "uabi").split(',').map(str::trim) {
                match ability {
                    "" | "Aloc" | "Avul" | "Amrf" => {}
                    a if self.casts.contains_key(&type_id(a)) => kit.push(type_id(a)),
                    a if self.dummy_auras.contains_key(&type_id(a)) => kit.push(type_id(a)),
                    // FOUNDATION checkpoint 50: an `Apxf` row is a payload the port prices as a
                    // channel the carrier fires by itself ([`crate::spell::Effect::PhoenixFire`],
                    // `Caps::phoenix_fire`), so a kit that carries one is placed and the volley
                    // starts. `e01C` (`A0FE`) is the census's type: a `ewsp` child with no weapon,
                    // `aare` 1,000, `acdn` 0.09 and `pxf1` 1,250.
                    a if self.phoenix_fires.contains_key(&type_id(a)) => kit.push(type_id(a)),
                    // FOUNDATION checkpoint 40/51: a **stat-free** `AId1` row is inert wherever it
                    // sits (every level's `Idef` 0, the rest attachment art), so a cast kit that
                    // carries one beside its active is placed - `e099` is `A097` (`AHbz`
                    // Blizzard) plus `A0ZQ`, and checkpoint 52 prices `A097` as a cast.
                    a if self.noop_rows.contains(&type_id(a)) => kit.push(type_id(a)),
                    _ => ok = false,
                }
            }
            if ok && !kit.is_empty() {
                out.insert(type_id(raw), kit);
            }
        }
        out
    }

    /// Whether a script-created dummy can neither act nor be acted on: a `w3u` child of `ewsp`
    /// (base `weapsOn` 0, [`crate::unit::BASE_ATTACK_TYPE_ROWS`]) that keeps attacks off (no own
    /// `uaen`, or 0) and whose own `uabi` is only `Aloc` (Locust: untargetable) and `Avul`
    /// (Invulnerable). Anything else (an own ability such as `A089`, a weapon, another parent) is
    /// unmodelled and keeps the handler unported.
    /// FOUNDATION checkpoint 17: a child of another parent is inert too when its own `uaen` is 0
    /// (attacks off whatever the parent's weapon) — `h0F5`/`h0C5` (`hfoo`, `uaen` 0) — and
    /// `Amrf` (Crow Form, koKR `NeutralAbilityStrings.txt` `[Amrf]` :1472) may sit in `uabi`: it
    /// only acts when ordered (`ravenform`), and an order the port does not model rolls back.
    /// The castable abilities a handler then gives such a dummy are `crate::spell::CastKind`.
    pub(crate) fn spell_inert(&self, raw: &str) -> bool {
        if self.field(raw, "uabi").is_none() {
            return false;
        }
        let attacks_off = match self.parent(raw) {
            Some(p) if UNARMED_PARENTS.contains(&p) => matches!(self.field(raw, "uaen"), None | Some(FieldValue::Int(0))),
            Some(_) => matches!(self.field(raw, "uaen"), Some(FieldValue::Int(0))),
            None => false,
        };
        attacks_off
            && self
                .text(raw, "uabi")
                .split(',')
                .map(str::trim)
                .all(|ability| matches!(ability, "" | "Aloc" | "Avul" | "Amrf"))
    }

    /// FOUNDATION checkpoint 32: every unit type's collision size, in game units - the radius
    /// `IsUnitInRangeLoc` adds to its distance test.
    ///
    /// It is the type's own `war3map.w3u` `ucol` ("Collision Size") when the row writes one, else
    /// its parent's `UnitBalance.slk` `collision` ([`crate::unit::BASE_COLLISION_ROWS`]); `None` for
    /// a type the map does not define and whose parent is not one of the 16 bases, so a read of
    /// such a unit rolls back instead of guessing a radius.
    ///
    /// The map writes `ucol` on 1,386 of its 1,408 types, 1,015 of those 0 (every script dummy),
    /// 15 on its lane and army bodies, 12 on `h026`/`h03J`/`h07M`/`h081`/`h0BW` and 31 on
    /// `h09S`/`e0K0`. Zero is what makes the two `IsUnitInRangeLoc(u,loc,60.)` sites (`Fht` :12746,
    /// `Interp` :54049) a pure distance test: the flying dummy they test is `e032`, a `ewsp` child
    /// whose own `ucol` is 0.
    pub fn spell_collision(&self, raw: &str) -> Option<f32> {
        if let Some(value) = self.field(raw, "ucol") {
            return match value {
                FieldValue::Int(v) => Some(*v as f32),
                FieldValue::Float(v) => Some(*v),
                _ => None,
            };
        }
        self.parent(raw).and_then(crate::unit::base_collision)
    }

    /// [`Self::order_only_kits`] as the layer's table (`crate::spell::LayerTables`).
    pub fn spell_order_only_kits(&self) -> BTreeMap<i32, Vec<i32>> {
        self.order_only_kits.clone()
    }

    /// [`Self::noop_kits`] as the layer's table (`crate::spell::LayerTables`).
    pub fn spell_noop_kits(&self) -> BTreeMap<i32, Vec<i32>> {
        self.noop_kits.clone()
    }

    /// FOUNDATION checkpoint 35: every rawcode the map's `war3map.w3q` defines as an upgrade - the
    /// ids a `GetPlayerTechCount`/`GetPlayerTechResearched` read may answer for. The 110 rows are the
    /// map's whole upgrade table (`UpgradeTable::w3q.entries`), and the script's tech reads name 24
    /// of them (`:10866`, `:52940`, `:65335`, `:73769`, the `MSF` cascade `:20438-:20465` and
    /// `S8o`'s two conditions `:27201`/`:27326`).
    pub fn spell_upgrades(&self) -> BTreeSet<i32> {
        use crate::spell::type_id;
        self.upgrades.w3q.entries.keys().map(|id| type_id(id)).collect()
    }

    /// [`Self::order_only_rows`] as the layer's table.
    pub fn spell_order_only_rows(&self) -> BTreeMap<i32, String> {
        self.order_only_rows.clone()
    }

    /// [`Self::spell_collision`] over every type the map defines, by id: the table the spell layer's
    /// `IsUnitInRangeLoc` reads (a script dummy's type is whatever `CreateUnit*` was given).
    pub fn spell_collisions(&self) -> BTreeMap<i32, f32> {
        self.units
            .keys()
            .filter_map(|raw| self.spell_collision(raw).map(|radius| (crate::spell::type_id(raw), radius)))
            .collect()
    }

    /// [`Self::spell_move_speed_resolved`] over every type the map defines, by id: the table the
    /// spell layer's `GetUnitMoveSpeed` reads (FOUNDATION checkpoint 34).
    pub fn spell_speeds(&self) -> BTreeMap<i32, f32> {
        self.units
            .keys()
            .filter_map(|raw| self.spell_move_speed_resolved(raw).map(|speed| (crate::spell::type_id(raw), speed)))
            .collect()
    }

    /// Mana pool of a non-hero unit type: (initial, maximum, regeneration per second) from its own
    /// `umpi`/`umpm`/`umpr`, else the `w3u` parent's base value (CASC 3.0.1.24371
    /// `Units/UnitBalance.slk` `mana0`/`manaN`/`regenMana`, `scratch/step43/wc3data/base/base_units.json`:
    /// every parent below is 0/0/0 except `nfgo` 1000/1000/5.0 and `Hvwd` 200/0/0.01). `None` for
    /// unknown parents. FOUNDATION checkpoint 16.
    ///
    /// FOUNDATION checkpoint 18: heroes (an upper-case rawcode) too. The engine adds
    /// `IntManaBonus * INT` to the maximum (Warsmash `CAbilityHero.recalculateAllStats`); this map
    /// sets `IntManaBonus=0` (`war3mapMisc.txt`), so the maximum is the type's own. A map with a
    /// nonzero bonus gets `None` (attribute-dependent maximum, unmodelled). The hero's
    /// `INT * IntRegenBonus` regeneration term is added per unit by
    /// [`EpisodeState::spell_mana_now`].
    pub(crate) fn populate_spell_static(&mut self) {
        let raws: Vec<String> = self.entry_index.keys().cloned().collect();
        let mut table = std::collections::HashMap::with_capacity(raws.len());
        for raw in raws {
            let base_set = self.compute_spell_classes(&raw);
            let mut hero_set = base_set.clone();
            hero_set.insert("hero".to_owned());
            let mut sapper_set = base_set.clone();
            sapper_set.insert("sapper".to_owned());
            let classes_base = crate::spell::ClassSet::new(base_set);
            let classes_hero = crate::spell::ClassSet::new(hero_set);
            let classes_sapper = crate::spell::ClassSet::new(sapper_set);
            let uabi = crate::spell::uabi_levels(&self.text(&raw, "uabi"));
            let uabi_arc = crate::jass_vm::AbilityMap::new(uabi.clone());
            let life_row = self.compute_spell_life_row(&raw);
            let mana = self.compute_spell_mana(&raw);
            let umvs_f64 = match self.field(&raw, "umvs") {
                Some(FieldValue::Int(v)) => Some(f64::from(*v)),
                Some(FieldValue::Float(v)) => Some(f64::from(*v)),
                _ => None,
            };
            let move_speed = umvs_f64.map(|v| v as f32);
            let acquire_range = self.compute_spell_acquire_range(&raw);
            let prop_window_deg = self.compute_spell_prop_window_degrees(&raw);
            let prop_window_rad = prop_window_deg.map(f32::to_radians);
            table.insert(
                raw,
                SpellUnitStatic {
                    classes_base,
                    classes_hero,
                    classes_sapper,
                    uabi,
                    uabi_arc,
                    life_row,
                    mana,
                    umvs_f64,
                    move_speed,
                    acquire_range,
                    prop_window_rad,
                    prop_window_deg,
                },
            );
        }
        self.spell_static = table;
    }

    #[inline]
    pub fn umvs_or(&self, raw: &str, default: f64) -> f64 {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.umvs_f64.unwrap_or(default);
        }
        self.real_or(raw, "umvs", default)
    }

    pub fn spell_mana(&self, raw: &str) -> Option<(f64, f64, f64)> {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.mana;
        }
        self.compute_spell_mana(raw)
    }

    fn compute_spell_mana(&self, raw: &str) -> Option<(f64, f64, f64)> {
        // The engine treats an upper-case rawcode as a hero whatever its `w3u` parent.
        if raw.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && self.misc.int_mana_bonus() != 0.0 {
            return None;
        }
        const BASE_MANA: &[(&str, f64, f64, f64)] = &[
            ("ewsp", 0.0, 0.0, 0.0),
            ("hbla", 0.0, 0.0, 0.0),
            ("hfoo", 0.0, 0.0, 0.0),
            ("hhou", 0.0, 0.0, 0.0),
            ("hpea", 0.0, 0.0, 0.0),
            ("hrif", 0.0, 0.0, 0.0),
            ("hvlt", 0.0, 0.0, 0.0),
            ("ncp2", 0.0, 0.0, 0.0),
            ("ndog", 0.0, 0.0, 0.0),
            ("nfgo", 1000.0, 1000.0, 5.0),
            ("Hvwd", 200.0, 0.0, 0.01),
            ("nfro", 0.0, 0.0, 0.0),
            ("nrac", 0.0, 0.0, 0.0),
            ("ogru", 0.0, 0.0, 0.0),
            ("otbk", 0.0, 0.0, 0.0),
            ("ushd", 0.0, 0.0, 0.0),
        ];
        let parent = self.parent(raw)?;
        let base = BASE_MANA.iter().find(|row| row.0 == parent)?;
        let own = |field: &str, base: f64| match self.field(raw, field) {
            Some(FieldValue::Int(v)) => f64::from(*v),
            Some(FieldValue::Float(v)) => f64::from(*v),
            _ => base,
        };
        let max = own("umpm", base.2);
        Some((own("umpi", base.1).min(max), max, own("umpr", base.3)))
    }

    /// Life pool of a non-hero unit type: (maximum = initial, regeneration per second) from its own
    /// `uhpm`/`uhpr`/`uhrt`, else the parent's base value (CASC 3.0.1.24371
    /// `Units/UnitBalance.slk` `HP`/`regenHP`/`regenType`, `scratch/step43/wc3data/base/base_units.json`).
    /// Regeneration counts only for `regenType` `always` (0 for `none`); `night`/`blight` depend on
    /// the day cycle and creep, unmodelled, so those are `None`, as are heroes whose map sets a
    /// nonzero STR term (their life then depends on Strength) and unknown parents. FOUNDATION
    /// checkpoint 16.
    ///
    /// A hero body's pool goes through [`Self::spell_life_hero`]: this row is the **type's** own
    /// pool, the number the hero model's STR term is added to.
    pub fn spell_life(&self, raw: &str) -> Option<(f64, f64)> {
        // FOUNDATION checkpoint 18: a hero's maximum life and regeneration add
        // `StrHitPointBonus * STR` and `StrRegenBonus * STR` (Warsmash
        // `CAbilityHero.recalculateAllStats`); this map sets both to 0 (`war3mapMisc.txt`), so a
        // hero's pool is the type's own. With a nonzero bonus the type row is not the whole pool,
        // so it is refused here and answered by [`Self::spell_life_hero`].
        if raw.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && (self.misc.str_hit_point_bonus() != 0.0 || self.misc.str_regen_bonus() != 0.0)
        {
            return None;
        }
        self.spell_life_row(raw)
    }

    /// FOUNDATION checkpoint 58: a **hero** body's life pool - the type's own row
    /// ([`Self::spell_life_row`]) with the hero model's own terms applied at the body's current
    /// Strength ([`crate::hero::HeroStats::max_life`] / [`crate::hero::HeroStats::life_regen`]).
    ///
    /// This is the residual the `trait` family kept as "a hero army body's pool ... which the port
    /// keeps nowhere": the engine gives a hero a pool like any other body (its type's `uhpm` plus
    /// `StrHitPointBonus * STR`, and `StrRegenBonus * STR` on the rate), and both halves are map
    /// data the port already holds, so a script `UnitDamageTarget`/`UnitDamagePoint` on one has
    /// somewhere to land. On this map the two constants are 0 (`war3mapMisc.txt`), so the pool is
    /// the type row and the number is exactly what a script-visible `GetUnitState` read answers.
    pub fn spell_life_hero(&self, raw: &str, hero: &crate::hero::HeroStats) -> Option<(f64, f64)> {
        let (type_life, type_regen) = self.spell_life_row(raw)?;
        Some((
            hero.max_life(type_life, &self.misc),
            hero.life_regen(type_regen, &self.misc),
        ))
    }

    /// The starting pool of a body of `raw` whose hero state, if any, is the type's own level 1 -
    /// the pool a `CreateUnit` of the type starts with.
    pub fn spell_life_start(&self, raw: &str) -> Option<(f64, f64)> {
        match self.hero_stats(raw) {
            Some(hero) => self.spell_life_hero(raw, &hero),
            None => self.spell_life(raw),
        }
    }

    /// The type row behind [`Self::spell_life`], without the hero guard.
    pub(crate) fn spell_life_row(&self, raw: &str) -> Option<(f64, f64)> {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.life_row;
        }
        self.compute_spell_life_row(raw)
    }

    fn compute_spell_life_row(&self, raw: &str) -> Option<(f64, f64)> {
        const BASE_LIFE: &[(&str, f64, f64, &str)] = &[
            ("ewsp", 120.0, 0.5, "night"),
            ("hbla", 1200.0, 0.0, "none"),
            ("hfoo", 420.0, 0.25, "always"),
            ("hhou", 500.0, 0.0, "none"),
            ("hpea", 220.0, 0.25, "always"),
            ("hrif", 520.0, 0.25, "always"),
            ("hvlt", 485.0, 0.0, "none"),
            ("ncp2", 150000.0, 0.0, "none"),
            ("ndog", 15.0, 0.5, "always"),
            ("nfgo", 4000.0, 10.0, "always"),
            ("Hvwd", 100.0, 0.25, "always"),
            ("nfro", 15.0, 0.5, "always"),
            ("nrac", 15.0, 0.5, "always"),
            ("ogru", 700.0, 0.25, "always"),
            ("otbk", 450.0, 0.25, "always"),
            ("ushd", 125.0, 2.0, "blight"),
        ];
        let parent = self.parent(raw)?;
        let base = BASE_LIFE.iter().find(|row| row.0 == parent)?;
        let own = |field: &str, base: f64| match self.field(raw, field) {
            Some(FieldValue::Int(v)) => f64::from(*v),
            Some(FieldValue::Float(v)) => f64::from(*v),
            _ => base,
        };
        let kind = match self.text(raw, "uhrt") {
            t if t.is_empty() => base.3.to_string(),
            t => t,
        };
        let regen = match kind.as_str() {
            "always" => own("uhpr", base.2),
            "none" => 0.0,
            _ => return None,
        };
        Some((own("uhpm", base.1), regen))
    }

    /// FOUNDATION checkpoint 30: the own `uabi` of `raw` at level 1 - the abilities a unit of that
    /// type starts with. The engine gives a unit its type's abilities at level 1 (the rule
    /// checkpoint 27 reads for a morph form's `uabi`); a row that leaves `uabi` to its parent is not
    /// resolved here, so such a body starts with none, which is the pre-checkpoint-30 answer.
    pub fn spell_uabi(&self, raw: &str) -> BTreeMap<i32, i32> {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.uabi.clone();
        }
        crate::spell::uabi_levels(&self.text(raw, "uabi"))
    }

    /// `utyp` classification words of `raw` (own field, as [`Self::is_mechanical`] reads it).
    ///
    /// FOUNDATION checkpoint 17 adds what targets allowed reads: `targ:<word>` for each `utar`
    /// (Combat - Targeted As) word, own field else the parent's `UnitData.slk` `targType`
    /// ([`crate::unit::BASE_TARGETED_AS_ROWS`], all 16 parents; checkpoint 30 completed the list,
    /// which had left out `Hvwd`, the hero base, so no hero body could answer a targ word), and
    /// `invulnerable` when the own `uabi` holds `Avul` (Hive thread 370653: "Invulnerable is set
    /// via Invulnerability (Neutral Passive) ability").
    pub fn spell_classes(&self, raw: &str) -> crate::spell::ClassSet {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.classes_base.clone();
        }
        crate::spell::ClassSet::new(self.compute_spell_classes(raw))
    }

    fn compute_spell_classes(&self, raw: &str) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = self
            .text(raw, "utyp")
            .split(',')
            .map(|flag| flag.trim().to_owned())
            .filter(|flag| !flag.is_empty() && flag != "_")
            .collect();
        let own = self.text(raw, "utar");
        let targ = if own.trim().is_empty() || own.trim() == "_" {
            self.parent(raw)
                .and_then(crate::unit::base_targeted_as)
                .unwrap_or("")
                .to_owned()
        } else {
            own
        };
        out.extend(targ.split(',').map(str::trim).filter(|w| !w.is_empty() && *w != "_").map(|w| format!("targ:{w}")));
        if self.text(raw, "uabi").split(',').any(|a| a.trim() == "Avul") {
            out.insert("invulnerable".to_owned());
        }
        out
    }

    /// `A04M` (`AId1`) armour at `level`: `Idef@level` from `war3map.w3a`, 0 when absent.
    pub fn a04m_armor(&self, level: u32) -> f64 {
        self.ladder_armor(crate::spell::A04M, level)
    }

    /// FOUNDATION checkpoint 37: the armour an `AId1` ladder row (`A04M`/`A04N`/`A04O`/`A04P`) adds
    /// at `level`, 0 when the row does not carry it or the level is 0. `Idef` is written at every
    /// level of all four rows, so a missing level is a row the map does not define.
    pub fn ladder_armor(&self, ability: i32, level: u32) -> f64 {
        if level == 0 {
            return 0.0;
        }
        let Some(values) = self.armor_ladders.get(&ability) else { return 0.0 };
        let index = (level as usize - 1).min(values.len().saturating_sub(1));
        values.get(index).copied().unwrap_or(0.0)
    }

    /// FOUNDATION checkpoint 37: `A04R`'s `isr2` at `level` - the `AIsr` ("Runed Bracers")
    /// magic-damage reduction fraction `oUt` (`:8094`) stacks (`0.0..-0.25`), 0 when absent.
    /// In WC3 `AIsr`, damage taken is `1.0 - isr2`, so negative `isr2` amplifies magic damage
    /// (level 26 `isr2 = -0.25` => `1.25x` magic damage taken).
    pub fn a04r_taken(&self, level: u32) -> f64 {
        if level == 0 {
            return 0.0;
        }
        let index = (level as usize - 1).min(self.a04r_isr2.len().saturating_sub(1));
        self.a04r_isr2.get(index).copied().unwrap_or(0.0)
    }

    /// Look up an `AOae` / `ACac` aura row at 1-based `level` (clamped to the table's max level).
    pub fn aura_ext_at(&self, ability: &str, level: u32) -> Option<(DataAuraExtent, f64)> {
        if let Some(levels) = self.aura_ext_levels.get(ability) {
            if !levels.is_empty() {
                let idx = (level.max(1) as usize - 1).min(levels.len() - 1);
                return levels.get(idx).copied();
            }
        }
        self.aura_ext_rows.get(ability).copied()
    }

    /// Flat HP bonus from Gorosei `R00S` (lane creeps, +1M/level) and `R01W` (bosses, +1M/level)
    /// researched on `Player(6)` (`war3map-recovered.j:12499-12572`, `war3map.w3q` `Robs` `rhpx`).
    pub fn gorosei_flat_hp(&self, raw: &str, r00s_level: u32, r01w_level: u32) -> f64 {
        if r00s_level == 0 && r01w_level == 0 {
            return 0.0;
        }
        let upgrades = self.text(raw, "upgr");
        let mut flat = 0.0;
        for up in upgrades.split(',').map(str::trim) {
            if up == "R00S" && r00s_level > 0 {
                flat += f64::from(r00s_level) * 1_000_000.0;
            } else if up == "R01W" && r01w_level > 0 {
                flat += f64::from(r01w_level) * 1_000_000.0;
            }
        }
        flat
    }

    /// `LEt(unit, 1)` (`:5994-:5999`) on a unit at `A04M` level `level`: an absent ability is added
    /// (level 1) and then raised by one, so the first stack lands at level 2; the level stops at
    /// the row's `alev` (the length of `Idef`).
    pub fn a04m_after_stack(&self, level: u32) -> u32 {
        let next = level.max(1) + 1;
        let levels = self.armor_ladders.get(&crate::spell::A04M).map_or(0, Vec::len);
        next.min(levels.max(1) as u32)
    }

    /// `str(f.get(field, ""))` for the string fields the simulator reads.
    pub fn text(&self, raw: &str, field: &str) -> String {
        match self.field(raw, field) {
            Some(FieldValue::Str(text)) => text.clone(),
            Some(FieldValue::Int(value)) => value.to_string(),
            Some(FieldValue::Float(value)) => format!("{}", f64::from(*value)),
            None => String::new(),
        }
    }

    /// FOUNDATION checkpoint 22: the type's own `umvs` movement speed (`war3map.w3u`
    /// `Movement - Speed Base`). A type that does not override it inherits a base SLK row the .w3x
    /// does not carry - the same gap `docs/engine-external-evidence.md` Step43 records for the wave
    /// units' attack range - so the answer is `None` (unmodelled) rather than a guess.
    pub fn spell_move_speed(&self, raw: &str) -> Option<f32> {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.move_speed;
        }
        match self.field(raw, "umvs") {
            Some(FieldValue::Int(value)) => Some(*value as f32),
            Some(FieldValue::Float(value)) => Some(*value as f32),
            _ => None,
        }
    }

    /// FOUNDATION checkpoint 34: the type's movement speed **with the base SLK row filled in** - the
    /// type's own `umvs`, else its parent's `UnitBalance.slk` `spd` ([`crate::unit::BASE_SPEED_ROWS`]),
    /// the row the object editor calls "Movement - Speed Base" and Hive thread 256128 names the
    /// engine's base. `None` for a type the map does not define and whose parent is not one of the
    /// 16 bases, so a read of such a unit still rolls back instead of guessing.
    pub fn spell_move_speed_resolved(&self, raw: &str) -> Option<f32> {
        self.spell_move_speed(raw)
            .or_else(|| self.parent(raw).and_then(crate::unit::base_speed))
    }

    /// FOUNDATION checkpoint 26: the unit's acquisition range `uacq` (`GetUnitAcquireRange`,
    /// common.j :17065) - "The range at which a unit/building/hero will automatically look for
    /// targets, and move or attack the target as necessary"
    /// (`docs/engine-external-evidence.md` Step43's World Editor entry).
    ///
    /// The type's own `war3map.w3u` `uacq` if it overrides it, else the base row of its `w3u`
    /// parent ([`crate::unit::BASE_WEAPON_ROWS`], the installed Warcraft III 3.0.1.24371
    /// `UnitWeapons.slk`, the same table Step43 quotes `hrif` acquire 600 from). Unlike `umvs`,
    /// the base row *is* in the port here, so a type that overrides nothing still resolves. A
    /// parent whose row carries no `acquire` (a weaponless base such as `ewsp`) stays unmodelled.
    pub fn spell_acquire_range(&self, raw: &str) -> Option<f32> {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.acquire_range;
        }
        self.compute_spell_acquire_range(raw)
    }

    fn compute_spell_acquire_range(&self, raw: &str) -> Option<f32> {
        match self.field(raw, "uacq") {
            Some(FieldValue::Int(value)) => return Some(*value as f32),
            Some(FieldValue::Float(value)) => return Some(*value as f32),
            _ => {}
        }
        let parent = self.parent(raw)?;
        crate::unit::BASE_WEAPON_ROWS.iter().find(|(base, _)| *base == parent).and_then(|(_, weapon)| weapon.acquire).map(|value| value as f32)
    }

    /// FOUNDATION checkpoint 28: the unit's propulsion window in **radians**, the unit of
    /// `GetUnitPropWindow` (common.j :17077: "Returns a unit's propulsion window angle in radians"),
    /// from the type's own `war3map.w3u` `uprw` ("Movement - Prop Window", degrees) or, when the row
    /// leaves it alone, the base `propWin` of its `w3u` parent ([`crate::unit::BASE_PROP_WINDOW_ROWS`],
    /// public mirror `theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitData.slk`).
    ///
    /// Both sources are degrees, which is the unit `Blizzard.j` `SetUnitPropWindowBJ` (:8380-:8390)
    /// converts from and `GetUnitDefaultPropWindow` (:17098-:17105) is documented in; the native pair
    /// itself speaks radians. The map's own `uprw` overrides are 65° (89 types), 180° (3) and 1° (1),
    /// and every one of the 16 parents carries 60° except `ushd` at 61°.
    ///
    /// This corrects the premise of checkpoints 22 and 23, which read the field `ucpt` as the prop
    /// window: `ucpt` is the unit's **cast point** (the values in this map - 0.0, 0.1, 0.125, 0.2,
    /// 0.225 s - are animation timings, and `h013` carries `ucpt` 0.225 beside `ucbs` 0.2, the cast
    /// backswing), while the prop window is `uprw`, which the object editor writes in degrees.
    pub fn spell_prop_window(&self, raw: &str) -> Option<f32> {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.prop_window_rad;
        }
        Some(self.spell_prop_window_degrees(raw)?.to_radians())
    }

    /// FOUNDATION checkpoint 29: the same row in its own unit - **degrees** - which is what
    /// `GetUnitDefaultPropWindow` (common.j :17098-:17108) answers and what `SetUnitPropWindowBJ`
    /// takes. Split out so the native pair (radians) and the default read (degrees) resolve one
    /// row instead of converting back and forth.
    pub fn spell_prop_window_degrees(&self, raw: &str) -> Option<f32> {
        if let Some(meta) = self.spell_static.get(raw) {
            return meta.prop_window_deg;
        }
        self.compute_spell_prop_window_degrees(raw)
    }

    fn compute_spell_prop_window_degrees(&self, raw: &str) -> Option<f32> {
        match self.field(raw, "uprw") {
            Some(FieldValue::Int(value)) => Some(*value as f32),
            Some(FieldValue::Float(value)) => Some(*value as f32),
            _ => {
                let parent = self.parent(raw)?;
                crate::unit::base_prop_window(&parent)
            }
        }
    }

    /// `episode.unit_abilities(raw)`.
    pub fn unit_abilities(&self, raw: &str) -> Vec<String> {
        self.text(raw, "uabi")
            .split(',')
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// `read_pool(name)`: `UnitPoolAddUnitType(name, $raw, 1.)` rows in script order.
    pub fn pool(&self, name: &str) -> Vec<String> {
        if let Some(cached) = self.pools.lock().expect("pools").get(name) {
            return cached.clone();
        }
        let needle = format!("call UnitPoolAddUnitType({name},$");
        let mut out = Vec::new();
        let mut index = 0;
        while let Some(at) = self.script[index..].find(&needle) {
            let start = index + at + needle.len();
            let rest = &self.script[start..];
            let hex: String = rest
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .take(8)
                .collect();
            if hex.len() == 8 && rest[hex.len()..].starts_with(",1.)") {
                out.push(latin1_rawcode(&hex));
            }
            index = start;
        }
        self.pools
            .lock()
            .expect("pools")
            .insert(name.to_owned(), out.clone());
        out
    }

/// The extra 광폭화 body the map adds on the 15th wave of every round.
///
/// `g0o` is the 0.5 s lane timer (`:18894-:18900`) and `Xk` counts its firings (`:52257`); at
/// `Xk==15` and while `gk<=4` (`:52274`) the map creates a SECOND unit of the round's own type
/// (`mv[Dk]`, the same raw `:52277` uses) at the alternate rect `q[m0o]`, announces "광폭화
/// 몬스터가 소환되었습니다" (`:52280`), and tags it: `A903`/`A902` (both base `AId1` with `Idef@1=0`,
/// so zero magnitude), `UNIT_TYPE_SAPPER`, `A08R` (base `Absk`, `bsk1=0`/`bsk2=0`, i.e. no damage
/// or speed change), `A08Q` (base `ACrk`, the creep-level row), `A08S`/`A12E` (base `ACnr`, exactly
/// 1,000,000 / 500,000 point damage in 900 radius at the `Lp` levels), and fly height 10 with scale
/// 2.82. `gk` caps it at 5 per round and `uk=35` (`:18899`) resets both counters each round, so the
/// extra body is the round's own unit with the same `uhpm`; nothing it carries changes a modelled
/// number on Easy/Normal, which take neither the `Lp==5` nor the `Lp==6` arm.
///
/// Because the raw is unchanged, the caller appends the same raw and the existing `uhpm`/`udef`/
/// `umvs` reads in [`MapData::round_spawn_units`] price it identically to the other 35 bodies.
    /// `episode.round_spawns(r, difficulty)`: `(raw, hp, armor, speed)` in the map's order.
    ///
    /// NOT YET MODELLED: the 광폭화 body. `g0o` (`:18894-:18900`) counts `Xk` (`:52257`) on the
    /// 0.5 s lane timer and at `Xk==15`, while `gk<=4` (`:52274`), creates a SECOND unit of the
    /// round's own raw (`mv[Dk]`, `:52277`) at the alternate rect `q[m0o]` and announces "광폭화
    /// 몬스터가 소환되었습니다" (`:52280`). `uk=35` (`:18899`) resets `Xk`/`gk` every round, so it
    /// is one extra body per round, five at most. Its tags (`A903`/`A902` base `AId1` with
    /// `Idef@1=0`, `UNIT_TYPE_SAPPER`, `A08R` base `Absk` with `bsk1=0`/`bsk2=0`, `A08Q` base
    /// `ACrk`, `A08S`/`A12E` base `ACnr` at 1,000,000/500,000 point damage in 900 radius on the
    /// `Lp` 5/6 arms only, fly height 10, scale 2.82) move no Easy/Normal number, so the body costs
    /// one extra `uhpm` on those rungs. It is absent from the Python oracle, so adding it here would
    /// break `golden-episodes` and every `env::tests` snapshot against `rust/oracle/golden.json`;
    /// the rule has to land in the oracle first, in the same change.
    pub fn round_spawn_units(
        &self,
        round: u32,
        difficulty: Difficulty,
    ) -> Result<Vec<(String, f64, f64, i64)>, EpisodeError> {
        self.round_spawn_units_for(round, difficulty, false)
    }

    /// [`Self::round_spawn_units`] with `autonomous` control over `rarm = level * udup`.
    pub fn round_spawn_units_for(
        &self,
        round: u32,
        difficulty: Difficulty,
        autonomous: bool,
    ) -> Result<Vec<(String, f64, f64, i64)>, EpisodeError> {
        let mut raws: Vec<String> = if round <= 50 && round.is_multiple_of(10) {
            vec![self.boss_id(round)?]
        } else {
            let unit = self.round_unit(round)?.to_owned();
            let mut wave = vec![unit; 35];
            if round > 50 && round.is_multiple_of(5) {
                wave.insert(0, self.boss_id(round)?);
            }
            wave
        };
        let mut out = Vec::new();
        for raw in raws.drain(..) {
            out.push(self.spawn_row_for(&raw, difficulty, autonomous)?);
        }
        Ok(out)
    }

    /// One Player(6) body's spawn numbers: `(raw, hp, armor, speed)` with the difficulty's line
    /// upgrades applied. `round_spawn_units` uses it for the wave and `episode::buy_mission` for a
    /// 미션 boss, because the map creates both with `CreateUnit(Player(6),...)` and every unit in
    /// that player's `upgr` list (`o00J` and `o02D`..`o02S` carry `R00O,R01E,R01D,R01C,R01B,R01A`)
    /// takes the researched line upgrades on creation.
    pub fn spawn_row(
        &self,
        raw: &str,
        difficulty: Difficulty,
    ) -> Result<(String, f64, f64, i64), EpisodeError> {
        self.spawn_row_for(raw, difficulty, false)
    }

    /// [`Self::spawn_row`] with `autonomous` applying WC3 `rarm = level * udup`.
    pub fn spawn_row_for(
        &self,
        raw: &str,
        difficulty: Difficulty,
        autonomous: bool,
    ) -> Result<(String, f64, f64, i64), EpisodeError> {
        let techs = line_techs(difficulty);
        let hp = self.real_or(raw, "uhpm", 0.0);
        if !self
            .units
            .get(raw)
            .is_some_and(|fields| fields.contains_key("uhpm"))
        {
            return Err(EpisodeError::UnknownUnit(raw.to_owned()));
        }
        let (hp_mult, armor_add) = self.tech_mods_with(raw, techs, autonomous);
        let armor = self.real_or(raw, "udef", 0.0) + armor_add;
        let speed = self.real_or(raw, "umvs", 300.0) + self.tech_speed(raw, techs);
        Ok((raw.to_owned(), hp * hp_mult, armor, speed as i64))
    }

    /// `episode.round_spawns` as [`LaneSpawn`] values.
    pub fn round_spawns(
        &self,
        round: u32,
        difficulty: Difficulty,
    ) -> Result<Vec<LaneSpawn>, EpisodeError> {
        Ok(self
            .round_spawn_units(round, difficulty)?
            .into_iter()
            .map(|(raw, hp, armor, speed)| LaneSpawn {
                raw,
                hp,
                armor,
                speed,
                side: LaneSide::Enemy,
            })
            .collect())
    }

    /// The lane body's raw for a round (`mv[r]`), borrowed from the table rather than copied:
    /// the round loop reads it at every attack site and the answer never changes for a round.
    pub(crate) fn round_unit(&self, round: u32) -> Result<&str, EpisodeError> {
        self.round_ids
            .get(&round)
            .map(String::as_str)
            .ok_or_else(|| EpisodeError::Script(format!("no mv[{round}] row")))
    }

    pub(crate) fn boss_id(&self, round: u32) -> Result<String, EpisodeError> {
        self.boss_ids
            .get(&round)
            .cloned()
            .ok_or_else(|| EpisodeError::Script(format!("no hp[{round}] row")))
    }

    pub(crate) fn w3q_field(&self, id: &str, field: &str) -> Option<&W3qValue> {
        self.upgrades
            .w3q
            .entries
            .get(id)?
            .fields
            .get(&(field.to_owned(), 0))
    }

    pub(crate) fn w3q_str(&self, id: &str, field: &str) -> String {
        match self.w3q_field(id, field) {
            Some(W3qValue::Str(value)) => {
                if let Some(rest) = value.strip_prefix("TRIGSTR_") {
                    rest.parse::<u32>()
                        .ok()
                        .and_then(|index| self.upgrades.strings.get(&index).cloned())
                        .unwrap_or_else(|| value.clone())
                } else {
                    value.clone()
                }
            }
            Some(value) => value.to_py_str(),
            None => String::new(),
        }
    }

    /// Signed WC3 `udup` (Defense Upgrade Bonus): restores negative `i32` values stored as `u32`
    /// by `objects::read_unit_fields_python_compat`, defaulting omitted `udup` to WC3's `2.0`.
    pub fn signed_udup(&self, raw: &str) -> f64 {
        match self.field(raw, "udup") {
            Some(FieldValue::Int(value)) => f64::from(*value as i32),
            Some(FieldValue::Float(value)) => f64::from(*value),
            _ => 2.0,
        }
    }

    /// `_tech_mods` with optional WC3 `rarm` formula (`level * signed_udup(raw)` vs `gba1`).
    pub(crate) fn tech_mods_with(
        &self,
        raw: &str,
        techs: &[(&str, f64)],
        rarm_uses_udup: bool,
    ) -> (f64, f64) {
        let upgrades = self.text(raw, "upgr");
        let ups: Vec<&str> = upgrades.split(',').collect();
        let (mut hp, mut armor) = (1.0f64, 0.0f64);
        for (id, level) in techs {
            if !ups.contains(id) {
                continue;
            }
            for index in 1..=4 {
                let effect = self.w3q_str(id, &format!("gef{index}"));
                if effect != "rhpo" && effect != "rarm" {
                    continue;
                }
                if effect == "rarm" && rarm_uses_udup {
                    armor += *level * self.signed_udup(raw);
                    continue;
                }
                let base = self.w3q_num(id, &format!("gba{index}"));
                let growth = self.w3q_num(id, &format!("gmo{index}"));
                // Python: round(...) then round(...), both at 6 decimals.
                let value = round_ties_even(base, 6) + round_ties_even(growth, 6) * (level - 1.0);
                if effect == "rhpo" {
                    hp += value;
                } else {
                    armor += value;
                }
            }
        }
        (hp, armor)
    }

    /// `_tech_speed`: `rmvx` rows, no rounding.
    pub(crate) fn tech_speed(&self, raw: &str, techs: &[(&str, f64)]) -> f64 {
        let upgrades = self.text(raw, "upgr");
        let ups: Vec<&str> = upgrades.split(',').collect();
        let mut speed = 0.0f64;
        for (id, level) in techs {
            if !ups.contains(id) || !self.upgrades.w3q.entries.contains_key(*id) {
                continue;
            }
            for index in 1..=4 {
                if self.w3q_str(id, &format!("gef{index}")) != "rmvx" {
                    continue;
                }
                speed += self.w3q_num(id, &format!("gba{index}"))
                    + self.w3q_num(id, &format!("gmo{index}")) * (level - 1.0);
            }
        }
        speed
    }

    pub(crate) fn w3q_num(&self, id: &str, field: &str) -> f64 {
        match self.w3q_field(id, field) {
            Some(W3qValue::Int(value)) => f64::from(*value),
            Some(W3qValue::Real(value)) => f64::from(*value),
            Some(W3qValue::Str(value)) => value.parse::<f64>().unwrap_or(0.0),
            None => 0.0,
        }
    }
}

pub(crate) fn round_ties_even(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    (value * factor).round_ties_even() / factor
}

pub(crate) fn latin1_rawcode(hex: &str) -> String {
    let mut out = String::new();
    let bytes = hex.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        let text = std::str::from_utf8(&bytes[index..index + 2]).unwrap_or("00");
        let value = u8::from_str_radix(text, 16).unwrap_or(0);
        out.push(char::from(value));
        index += 2;
    }
    out
}

/// The per-difficulty line techs (`episode.LINE_TECHS`), values rounded by the caller.
pub fn line_techs(difficulty: Difficulty) -> &'static [(&'static str, f64)] {
    match difficulty {
        Difficulty::Easy => &[("R01D", 1.0), ("R00Y", 1.0), ("R00O", 3.0), ("R00B", 1.0)],
        Difficulty::Normal => &[
            ("R01E", 1.0),
            ("R00Z", 1.0),
            ("R00O", 3.0),
            ("R00N", 1.0),
            ("R00A", 1.0),
        ],
        Difficulty::Hard => &[
            ("R024", 1.0),
            ("R00O", 2.0),
            ("R00K", 1.0),
            ("R00T", 1.0),
            ("R00V", 2.0),
            ("R00U", 2.0),
            ("R00W", 2.0),
            ("R00A", 5.0),
        ],
        Difficulty::Hell => &[
            ("R024", 2.0),
            ("R00O", 1.0),
            ("R00J", 7.0),
            ("R00L", 1.0),
            ("R00A", 10.0),
            ("R00T", 2.0),
            ("R00V", 5.0),
            ("R00U", 5.0),
            ("R00W", 7.0),
        ],
        Difficulty::God => &[
            ("R01R", 1.0),
            ("R024", 3.0),
            ("R00O", 1.0),
            ("R00J", 10.0),
            ("R00M", 1.0),
            ("R00A", 14.0),
            ("R00T", 3.0),
            ("R00V", 6.0),
            ("R00U", 7.0),
            ("R00W", 8.0),
        ],
        Difficulty::Nightmare => &[
            ("R01R", 1.0),
            ("R024", 3.0),
            ("R00J", 11.0),
            ("R02M", 1.0),
            ("R00A", 15.0),
            ("R00T", 4.0),
            ("R00V", 6.0),
            ("R00U", 8.0),
            ("R00W", 9.0),
        ],
    }
}
