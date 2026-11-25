//! Reading the unpack: the id maps, the indexed rawcodes, the recipe order, the w3a parser,
//! and the spell-spec builders that turn the ability table into `crate::spell` specs.

use super::*;

// ---------------------------------------------------------------------------
// map parsing helpers
// ---------------------------------------------------------------------------

pub(crate) fn find_unpack_dir() -> Option<PathBuf> {
    let mut starts: Vec<PathBuf> = Vec::new();
    starts.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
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

pub(crate) fn read_id_map(script: &str, prefix: &str) -> Result<BTreeMap<u32, String>, EpisodeError> {
    let mut out = BTreeMap::new();
    let mut index = 0;
    while let Some(at) = script[index..].find(prefix) {
        let start = index + at;
        let end = script[start..]
            .find('\n')
            .map(|offset| start + offset)
            .unwrap_or(script.len());
        let line = &script[start..end];
        index = start + prefix.len();
        let Some((left, right)) = line.split_once('=') else {
            continue;
        };
        if !right.contains('$') {
            continue;
        }
        let round: u32 = left
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'))
            .and_then(|(value, _)| value.trim().parse().ok())
            .ok_or_else(|| EpisodeError::Script(format!("bad id line {line:?}")))?;
        let hex = right.trim().trim_start_matches('$');
        let value = u32::from_str_radix(hex, 16)
            .map_err(|_| EpisodeError::Script(format!("bad rawcode {right:?}")))?;
        out.insert(round, crate::unpack::jass_rawcode(value));
    }
    Ok(out)
}

/// Read a map array written as set name[i]=$HEX, in index order.
pub(crate) fn read_indexed_rawcodes(script: &str, prefix: &str) -> Result<Vec<String>, EpisodeError> {
    let mut found: BTreeMap<usize, String> = BTreeMap::new();
    let mut index = 0;
    while let Some(at) = script[index..].find(prefix) {
        let start = index + at;
        let end = script[start..]
            .find('\n')
            .map(|offset| start + offset)
            .unwrap_or(script.len());
        let line = &script[start..end];
        index = start + prefix.len();
        let Some((left, right)) = line.split_once('=') else {
            continue;
        };
        let Some(position) = left
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'))
            .and_then(|(value, _)| value.trim().parse::<usize>().ok())
        else {
            continue;
        };
        let hex = right.trim().trim_start_matches('$');
        let Ok(value) = u32::from_str_radix(hex, 16) else {
            continue;
        };
        found.insert(position, crate::unpack::jass_rawcode(value));
    }
    Ok(found.into_values().collect())
}

pub(crate) fn recipe_script_order(script: &str) -> Result<Vec<String>, EpisodeError> {
    let needle = "call SaveBoolean(ok,$";
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut index = 0;
    while let Some(at) = script[index..].find(needle) {
        let start = index + at + needle.len();
        let rest = &script[start..];
        let hex: String = rest
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .take(8)
            .collect();
        index = start;
        if hex.len() != 8 {
            continue;
        }
        let ability = latin1_rawcode(&hex);
        if seen.insert(ability.clone()) {
            out.push(ability);
        }
    }
    if out.is_empty() {
        return Err(EpisodeError::Script("no recipe markers".to_owned()));
    }
    Ok(out)
}

pub(crate) type AbilTable = BTreeMap<String, (String, BTreeMap<(String, i32), AbilValue>)>;

/// Highest ability level any `AHad` row in this map uses. `A0QJ` registers eleven `Had1` rows
/// (`:85020` scales `-5 * (level - 1)` up to level 11, `:53643` caps it at 11).
pub(crate) const MAX_ABILITY_LEVEL: i32 = 16;

/// `data_skills.read_w3a`: same container as w3u plus the level word.
pub(crate) fn parse_w3a(data: &[u8]) -> Result<AbilTable, String> {
    let mut pos = 4usize;
    let mut out = AbilTable::new();
    let read_i32 = |pos: &mut usize| -> Result<i32, String> {
        if *pos + 4 > data.len() {
            return Err("w3a truncated".to_owned());
        }
        let value = i32::from_le_bytes(data[*pos..*pos + 4].try_into().unwrap());
        *pos += 4;
        Ok(value)
    };
    for _ in 0..2 {
        let count = read_i32(&mut pos)?;
        for _ in 0..count {
            if pos + 8 > data.len() {
                return Err("w3a truncated".to_owned());
            }
            let original = String::from_utf8_lossy(&data[pos..pos + 4]).into_owned();
            let custom = String::from_utf8_lossy(&data[pos + 4..pos + 8])
                .trim_end_matches('\0')
                .to_owned();
            pos += 8;
            let mods = read_i32(&mut pos)?;
            let mut fields = BTreeMap::new();
            for _ in 0..mods {
                if pos + 4 > data.len() {
                    return Err("w3a truncated".to_owned());
                }
                let field_id = String::from_utf8_lossy(&data[pos..pos + 4]).into_owned();
                pos += 4;
                let kind = read_i32(&mut pos)?;
                let level = read_i32(&mut pos)?;
                let _unused = read_i32(&mut pos)?;
                let value = match kind {
                    0 => AbilValue::Int(read_i32(&mut pos)?),
                    1 | 2 => {
                        if pos + 4 > data.len() {
                            return Err("w3a truncated".to_owned());
                        }
                        let value = f32::from_le_bytes(data[pos..pos + 4].try_into().unwrap());
                        pos += 4;
                        AbilValue::Real(value)
                    }
                    _ => {
                        let end = data[pos..]
                            .iter()
                            .position(|&byte| byte == 0)
                            .map(|offset| pos + offset)
                            .ok_or_else(|| "w3a unterminated string".to_owned())?;
                        let value = String::from_utf8_lossy(&data[pos..end]).into_owned();
                        pos = end + 1;
                        AbilValue::Str(value)
                    }
                };
                pos += 4;
                fields.insert((field_id, level), value);
            }
            let key = if custom.is_empty() {
                original.clone()
            } else {
                custom
            };
            out.insert(key, (original, fields));
        }
    }
    Ok(out)
}

pub(crate) fn abil_value<'a>(
    table: &'a AbilTable,
    ability: &str,
    field: &str,
    level: i32,
) -> Option<&'a AbilValue> {
    table.get(ability)?.1.get(&(field.to_owned(), level))
}

/// FOUNDATION checkpoint 17: the castable dummy abilities (`crate::spell::CastKind`) of
/// `war3map.w3a`. Field ids per CASC `AbilityMetaData.slk`: `Htb1` = `Awfb` `DataA`, `Ufa1`/`Ufa2`
/// = `AUfa` `DataA`/`DataB`, `Blo1`/`Blo2` = `Ablo` `DataA`/`DataB`, `adur` `Dur`, `ahdu`
/// `HeroDur`, `amcs` `Cost`, `aran` `Rng`, `atar` `targs`, `abuf` `BuffID`, `alev` `levels`,
/// `aord` the order string, `amsp` the missile speed. A field the map leaves alone takes the CASC
/// 3.0.1.24371 `AbilityData.slk` base value (`scratch/step43/wc3data/base/base_abilities.json`).
/// FOUNDATION checkpoint 18: dummy parents whose base unit has its attacks off (CASC 3.0.1.24371
/// `Units/UnitWeapons.slk` `weapsOn` 0, `scratch/step43/wc3data/base/base_units.json` `uaen` 0):
/// `ewsp` (already used since checkpoint 15), `hhou`, `hbla`, `hvlt`, `ncp2`. A child with no own
/// `uaen` keeps them off, e.g. the A11Y phase-2 dummy `h04V` (`hhou`, `uabi` `Avul,Aloc`).
pub(crate) const UNARMED_PARENTS: [&str; 5] = ["ewsp", "hhou", "hbla", "hvlt", "ncp2"];
pub(crate) fn spell_casts(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::CastSpec> {
    use crate::spell::{type_id, CastKind, CastLevel, CastSpec};
    // (levels, DataA by level, DataB by level, Dur, HeroDur, Cost, Rng, targs, BuffID, Area)
    type Base = (i32, &'static [f32], &'static [f32], f32, f32, f32, f32, &'static str, &'static str, f32);
    // FOUNDATION checkpoint 40: the `AUcs` channel's three other numbers, as the CASC 3.0.1.24371
    // `AbilityData.slk` row carries them (`DataB` 300 max damage, `DataC` 800 distance, `DataD` 300
    // final area), with the JASS hints names the same sheet gives them
    // (`ABILITY_RLF_MAX_DAMAGE_UCS2`, `ABILITY_RLF_DISTANCE_UCS3`, `ABILITY_RLF_FINAL_AREA_UCS4`,
    // `scratch/cp31/common.lua` :1106-:1108).
    const AUCS_CHANNEL: (f32, f32, f32) = (300.0, 800.0, 300.0);
    const AWFB: Base = (1, &[100.0], &[0.0], 2.0, 2.0, 75.0, 800.0, "air,ground,organic,enemy,neutral", "", 0.0);
    const AUFA: Base = (3, &[45.0], &[3.0, 5.0, 7.0, 7.0], 5.0, 5.0, 40.0, 800.0, "air,ground,friend,self,neutral", "BUfa", 0.0);
    const ABLO: Base = (1, &[0.4], &[0.25], 60.0, 60.0, 40.0, 600.0, "air,ground,friend,organic,self,neutral", "Bblo", 0.0);
    const ASLO: Base = (1, &[0.6], &[0.25], 60.0, 10.0, 50.0, 700.0, "air,ground,enemy", "Bslo", 0.0);
    // FOUNDATION checkpoint 30: `AUin` (the TFT Dreadlord's Inferno) from the CASC 3.0.1.24371
    // `AbilityData.slk` row (column set `targs`, `Cost`, `Rng`, `Area`, `Dur`/`HeroDur`, `DataA`/
    // `DataB`/`DataC`/`UnitID`, `BuffID`), read through `docs/engine-external-evidence.md`
    // `engine-external:inferno`: stock `ANin`/`AUin` L1 is damage 50, summon life 180, impact delay
    // 1, stun 4 (hero 2), area 250, range 900, cost 175. The buff column is the infernal's
    // presentation buff (`BNin`), not the stun, so the port does not read it as a buff id at all.
    const AUIN: Base = (1, &[50.0], &[180.0], 4.0, 2.0, 175.0, 900.0, "ground,structure,debris,enemy,neutral", "", 250.0);
    // FOUNDATION checkpoint 35: `AHtb` ("Mountain King - Thunder Bolt") from the same sheet: stock L1
    // is damage 100, stun 5 (hero 3), cost 75, range 600, targets "air,ground,debris,enemy,neutral,
    // organic", area `-` (0). The buff column is `BPSE`, a stock buff this map never defines and the
    // script never names, so - like `AUin`'s `abuf` - it is not read as a buff id: the cast lands the
    // unnamed stun (id 0) that `Awfb` lands.
    const AHTB: Base = (3, &[100.0], &[0.0], 5.0, 3.0, 75.0, 600.0, "air,ground,debris,enemy,neutral,organic", "", 0.0);
    // FOUNDATION checkpoint 35: `AUcs` ("Dreadlord - Carrion Swarm") from the same sheet: stock L1 is
    // `DataA1` 75 damage, `DataB1` 300 (the maximum total), `aare` 100 widening to 300 over 800,
    // cost 110, range 700, targets "ground,air,organic", buff `BUcs` (again a stock buff the map does
    // not define, and no map row writes an `abuf`). Only the rows whose `Ucs1` is 0 are admitted by
    // the host (they land nothing); the rest refuse on their damage.
    // FOUNDATION checkpoint 40: `AUcs`'s channel is `Ucs2` max damage / `Ucs3` distance / `Ucs4`
    // final area, all three read below; `data_b` stays 0 because no other base carries a second
    // damage column.
    const AUCS: Base = (1, &[75.0], &[300.0], 0.0, 0.0, 110.0, 700.0, "ground,air,organic", "", 100.0);
    // FOUNDATION checkpoint 45: the `armor_cut`, `tick`, `tick_interval`, `max_targets`,
    // `max_total`, `jumps`, `jump_reduction` and `damage_fraction` defaults, read from the same CASC
    // 3.0.1.24371 sheet (`scratch/cp31/AbilityData.slk`, the sheet `engine-external:ability-data-rows`
    // registers):
    //
    // * `AEfk` ("Warden - Fan of Knives"): 3 levels, `DataA1` 75 (damage per target), `DataB1` 300
    //   (maximum total damage), `Area1` 400, `Cost1` 100, `targs1` "air,ground,enemy,organic"; the
    //   "maximum number of targets" column is an integer field this sheet's real columns do not
    //   carry, and every map row writes `Efk3` itself.
    // * `AOcl` ("Farseer - Chain Lightning"): 3 levels, `DataA1` 85 damage, `DataB1` 4 targets hit,
    //   `DataC1` 0.15 reduction per target, `Area1` 500, `Rng1` 700, `Cost1` 120.
    // * `ANab` ("Alchemist - Acid Bomb"): 3 levels, `DataC1` 3 (`Nab3`, the armour penalty),
    //   `DataD1` 5 (`Nab4`, the primary damage), `DataE1` 3 (`Nab5`, the secondary damage),
    //   `DataF1` 1 (`Nab6`, the interval), `Dur1` 15, `Area1` 200, `Rng1` 700, `Cost1` 75, buff `BNab`,
    //   `targs1` "ground,enemy,neutral,organic,air". `DataA1`/`DataB1` are 0 - the movement and
    //   attack-speed reduction fields, which the map's rows also leave alone.
    // * `Afae` ("Faerie Fire"): 1 level, `DataA1` 4 (`Fae1`, the defence reduction), `Dur1` 120,
    //   `HeroDur1` 60, `Rng1` 700, `Cost1` 45, buff `Bfae`, `targs1` "air,ground,enemy,neutral".
    // * `Acht` ("Howl of Terror"): 1 level, `DataA1` 0.25 (`Roa1`, the damage-increase percent),
    //   `Dur1` 10, `Area1` 800, `Cost1` 100, buff `BNht`, `targs1` "air,ground,enemy,neutral".
    // * `Aroa` ("null roar (summoner)"): 1 level, `DataA1` 0, `Area1` 50, `Cost1` 50, `targs1`
    //   "notself", buff `Broa`.
    //
    // The `armor_cut`/`tick`/`jump` values are the integer/data columns above; a map row that writes
    // the field itself wins, which is every row this map casts.
    type Extra = (f32, f32, f32, f32, f32, f32, f32, f32, f32, f32);
    // (armor_cut, tick, tick_interval, max_targets, max_total, jumps, jump_reduction, damage_fraction,
    // stun_duration, move_speed_slow)
    const NO_EXTRA: Extra = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    const AEFK: Extra = (0.0, 0.0, 0.0, 0.0, 300.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    const AOCL: Extra = (0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.15, 0.0, 0.0, 0.0);
    const ANAB: Extra = (3.0, 3.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    const AFAE: Extra = (4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    const ACHT: Extra = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25, 0.0, 0.0);
    const AROA: Extra = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    const AUSL: Extra = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    const AHBN: Extra = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    const AEFK_ROW: Base = (3, &[75.0], &[0.0], 0.0, 0.0, 100.0, 0.0, "air,ground,enemy,organic", "", 400.0);
    const AOCL_ROW: Base = (3, &[85.0], &[0.0], 0.0, 0.0, 120.0, 700.0, "air,ground,enemy,neutral,organic", "", 500.0);
    const ANAB_ROW: Base = (3, &[5.0], &[0.0], 15.0, 15.0, 75.0, 700.0, "ground,enemy,neutral,organic,air", "BNab", 200.0);
    const AFAE_ROW: Base = (1, &[4.0], &[0.0], 120.0, 60.0, 45.0, 700.0, "air,ground,enemy,neutral", "Bfae", 0.0);
    const ACHT_ROW: Base = (1, &[0.25], &[0.0], 10.0, 10.0, 100.0, 0.0, "air,ground,enemy,neutral", "BNht", 800.0);
    const AROA_ROW: Base = (1, &[0.0], &[0.0], 0.0, 0.0, 50.0, 0.0, "notself", "Broa", 50.0);
    // FOUNDATION checkpoint 47: the two bases this checkpoint prices carry **no base number the map
    // does not write**. An `AUsl` row's whole payload is its own `Usl1`/`adur`/`ahdu` and its
    // `atar`; an `AHbn` row's is its own `Hbn1` and the same three. Both map rows write every one of
    // them (A0CA/A10X `Usl1` = `adur` = `ahdu`; A0SG `Hbn1` 0.2, `adur`/`ahdu` 3600), so the base
    // row is zeros and a row that left one of them alone refuses at the cast arm instead of being
    // filled in from a sheet this repository does not ship.
    const AUSL_ROW: Base = (1, &[], &[], 0.0, 0.0, 0.0, 0.0, "", "", 0.0);
    const AHBN_ROW: Base = (1, &[], &[], 0.0, 0.0, 0.0, 0.0, "", "", 0.0);
    // FOUNDATION checkpoint 48: `Asds` ("Goblin Sapper - Self-Destruct") carries no base number the
    // map's row does not write either - `A03A` writes `Dda1` 500, `Dda2` 10000, `Dda3`/`Dda4` 0 and
    // `Sds1` 1 with `atar` air,enemies,ground - so the base row is zeros and a row that leaves one
    // of them alone lands 0 there (and refuses at the cast arm, never filled in).
    const ASDS_ROW: Base = (1, &[], &[], 0.0, 0.0, 0.0, 0.0, "", "", 0.0);
    // FOUNDATION checkpoint 52: `Aprg` ("Purge") from the reference contract registered as
    // `engine-external:purge`: one level, `DataA` 5 (the movement factor), `DataC` 400 (summoned-unit
    // damage), `DataD`/`DataE` 0 (unit/hero pause), `Dur` 15 / `HeroDur` 5, buff `Bprg`. The map's
    // four cast rows write every number they read themselves except `Prg1`, whose base 5 they inherit.
    const APRG_ROW: Base = (1, &[5.0], &[400.0], 15.0, 5.0, 0.0, 0.0, "air,ground", "Bprg", 0.0);
    // FOUNDATION checkpoint 52: `AHbz` ("Archmage - Blizzard") from the retail row the Tasyen field
    // test describes (`engine-external:blizzard`): `Hbz1` 6 waves of `Hbz2` 30 damage, `Hbz6` 0 (no
    // cap) and `Hbz5` 0 (no DoT). A map row that leaves `Hbz2` alone therefore inherits 30 damage
    // and refuses; the two rows this map casts write it to 0 themselves.
    const AHBZ_ROW: Base = (1, &[], &[], 0.0, 0.0, 0.0, 0.0, "", "", 0.0);
    // FOUNDATION checkpoint 55: the five bases the last thirteen walls needed, each its stock
    // `AbilityData.slk` row (`docs/engine-external-evidence.md` `engine-external:stampede`,
    // `:cluster-rockets`, `:silence-flags`, `:battle-roar`, `:forked-lightning`).
    //
    // * `ANst` ("Beast Master - Stampede"): `Nst1` 2, `Nst2` 55, `Nst3` 60, `Nst4` 275, `Nst5` 0.2,
    //   `Area` 1000, `Dur` 30, `Cost` 150, buff `BNst`, `targs1`
    //   "ground,structure,debris,enemy,neutral". The payload field the port reads is `Nst3` (damage
    //   per beast); the row's `Area` is the **spawn line's length**, not an area of effect, so the
    //   base's `area` is 0 here - a stampede's `aare` is a number the port does not read either way.
    // * `ANcs` ("Tinkerer - Cluster Rockets"): `Ncs1` 8.75, `Ncs2` 0.25, `Ncs3` 6, `Ncs4` 105,
    //   `Ncs5` 1, `Ncs6` 1.01, `Area` 200, `Dur` 1.01, `Cost` 70, buff `BNcs`, `targs1`
    //   "ground,enemy,neutral,structure". `Ncs5` is the structure **multiplier** whose stock value is
    //   1, not 0: a row that leaves it alone lets a building take full damage.
    // * `ANsi` ("Dark Ranger - Silence"): `Nsi1` 8 (the flag word for "spells"), `Nsi2`-`Nsi4` 0,
    //   `Area` 200, `Dur` 16, `HeroDur` 8, `Cost` 75, buff `BNsi`, `targs1`
    //   "air,ground,enemy,organic,neutral". A row that leaves `Nsi1` alone therefore inherits 8 and
    //   keeps refusing (the port models no channel block); only a row writing 0 is admitted.
    // * `ANbr` ("Battle Roar"): `Nbr1` 10, `Area` 650, `Dur`/`HeroDur` 10, `Cost` 50, buff `BNbr`,
    //   `targs1` "air,ground,friend,self".
    // * `ANfl` ("Sea Witch - Forked Lightning"): `Ocl1` 85, `Ocl2` 3, `Ucs3` 900, `Ucs4` 300,
    //   `Area` 125, `Dur` 0.7, `Cost` 110, no buff, `targs1` "air,ground,enemy,neutral,organic".
    const ANST_ROW: Base = (1, &[], &[], 30.0, 30.0, 150.0, 0.0, "ground,structure,debris,enemy,neutral", "BNst", 0.0);
    const ANCS_ROW: Base = (1, &[8.75], &[], 1.01, 1.01, 70.0, 0.0, "ground,enemy,neutral,structure", "BNcs", 200.0);
    const ANSI_ROW: Base = (1, &[8.0], &[], 16.0, 8.0, 75.0, 0.0, "air,ground,enemy,organic,neutral", "BNsi", 200.0);
    const ANBR_ROW: Base = (1, &[10.0], &[], 10.0, 10.0, 50.0, 0.0, "air,ground,friend,self", "BNbr", 650.0);
    const ANFL_ROW: Base = (1, &[85.0], &[], 0.7, 0.7, 110.0, 0.0, "air,ground,enemy,neutral,organic", "", 125.0);
    // FOUNDATION checkpoint 55: the field ids the five new bases add beyond [`Ids`] - the interval,
    // the sequence window, the wave count and the two signed speed fractions. A `""` means the base
    // has no such field, and the value is 0.
    //
    // (interval, sequence, waves, move speed, attack speed, interval default, sequence default)
    type Ticks = (&'static str, &'static str, &'static str, &'static str, &'static str, f32, f32);
    const NO_TICKS: Ticks = ("", "", "", "", "", 0.0, 0.0);
    const ANCS_TICKS: Ticks = ("Ncs2", "Ncs6", "", "", "", 0.25, 1.01);
    const ANSI_TICKS: Ticks = ("", "", "", "Nsi3", "Nsi4", 0.0, 0.0);
    const AHBZ_TICKS: Ticks = ("acas", "", "Hbz1", "", "", 0.0, 0.0);
    // The field ids each kind reads, in the same order as [`Extra`]; `""` is a field the base does
    // not carry (`AbilityMetaData.slk`'s per-base data columns).
    type Ids = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str);
    const NO_IDS: Ids = ("", "", "", "", "", "", "", "", "", "");
    const AEFK_IDS: Ids = ("", "", "", "Efk3", "Efk2", "", "", "", "", "");
    const AOCL_IDS: Ids = ("", "", "", "", "", "Ocl2", "Ocl3", "", "", "");
    // FOUNDATION checkpoint 55: `ANfl`'s only [`Ids`] slot is the target count, which sits in
    // `Ocl2` - the position `AOcl` also uses, with the meaning "number of targets hit".
    const AOCL_FL_IDS: Ids = ("", "", "", "Ocl2", "", "", "", "", "", "");
    const ANAB_IDS: Ids = ("Nab3", "Nab5", "Nab6", "", "", "", "", "", "", "");
    const AFAE_IDS: Ids = ("Fae1", "", "", "", "", "", "", "", "", "");
    const ACHT_IDS: Ids = ("", "", "", "", "", "", "", "Roa1", "", "");
    const AUSL_IDS: Ids = ("", "", "", "", "", "", "", "", "Usl1", "");
    const AHBN_IDS: Ids = ("", "", "", "", "", "", "", "", "", "Hbn1");
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        let Some(kind) = CastKind::from_base(original) else { continue };
        let (base, fa, fb, ex, ids) = match kind {
            CastKind::Firebolt => (AWFB, "Htb1", "", NO_EXTRA, NO_IDS),
            CastKind::FrostArmor => (AUFA, "Ufa1", "Ufa2", NO_EXTRA, NO_IDS),
            CastKind::Bloodlust => (ABLO, "Blo1", "Blo2", NO_EXTRA, NO_IDS),
            CastKind::Slow => (ASLO, "Slo1", "Slo2", NO_EXTRA, NO_IDS),
            CastKind::Inferno => (AUIN, "Uin1", "Uin2", NO_EXTRA, NO_IDS),
            CastKind::Thunderbolt => (AHTB, "Htb1", "", NO_EXTRA, NO_IDS),
            CastKind::CarrionSwarm => (AUCS, "Ucs1", "", NO_EXTRA, NO_IDS),
            CastKind::FanOfKnives => (AEFK_ROW, "Efk1", "", AEFK, AEFK_IDS),
            CastKind::ChainLightning => (AOCL_ROW, "Ocl1", "", AOCL, AOCL_IDS),
            CastKind::AcidBomb => (ANAB_ROW, "Nab4", "", ANAB, ANAB_IDS),
            CastKind::FaerieFire => (AFAE_ROW, "", "", AFAE, AFAE_IDS),
            CastKind::HowlOfTerror => (ACHT_ROW, "", "", ACHT, ACHT_IDS),
            CastKind::Roar => (AROA_ROW, "", "", AROA, ACHT_IDS),
            CastKind::Sleep => (AUSL_ROW, "", "", AUSL, AUSL_IDS),
            CastKind::Banish => (AHBN_ROW, "", "", AHBN, AHBN_IDS),
            CastKind::SelfDestruct => (ASDS_ROW, "Dda2", "", NO_EXTRA, NO_IDS),
            // `Prg1` is the movement factor (`data_a`), `Prg3` the summoned damage (`data_b`); the
            // pause window `Prg4` is read straight below (`Prg5` is the hero window, which no body
            // this map purges can be).
            CastKind::Purge => (APRG_ROW, "Prg1", "Prg3", NO_EXTRA, NO_IDS),
            // `Hbz2` is the wave damage (`data_a`); `Hbz5`/`Hbz6` are read straight below and
            // `Hbz1` (the wave count) through `max_targets`.
            CastKind::Blizzard => (AHBZ_ROW, "Hbz2", "", NO_EXTRA, NO_IDS),
            CastKind::Stampede => (ANST_ROW, "Nst3", "", NO_EXTRA, NO_IDS),
            // `Ncs1` is the per-interval damage (`data_a`); `Ncs2`/`Ncs4`/`Ncs5`/`Ncs6` are read
            // through [`Ticks`] and the budget/building slots below.
            CastKind::ClusterRockets => (ANCS_ROW, "Ncs1", "", NO_EXTRA, NO_IDS),
            // `Nsi1` is the flag word (`data_a`); its two fractions are [`Ticks`] fields.
            CastKind::Silence => (ANSI_ROW, "Nsi1", "", NO_EXTRA, NO_IDS),
            CastKind::BattleRoar => (ANBR_ROW, "Nbr1", "", NO_EXTRA, NO_IDS),
            // `Ocl2` (target count) is `max_targets`, `Ocl1` the damage - and deliberately **no**
            // data-B cap (`models::AOCL`'s reading is the chain's `Ocl2`; a forked wave must not
            // read its data-B as a total the way the carrion wave's `Ucs2` is).
            CastKind::ForkedLightning => (ANFL_ROW, "Ocl1", "", (0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0), AOCL_FL_IDS),
        };
        let (wave_max, wave_distance, wave_final) = match kind {
            CastKind::CarrionSwarm => AUCS_CHANNEL,
            // FOUNDATION checkpoint 55: the forked wave's corridor is the carrion wave's own
            // geometry (`Ucs3` distance, `Ucs4` final half-width), with **no** damage cap - its
            // data-B is the target count, which [`AOCL_FL_IDS`] reads into `max_targets`.
            CastKind::ForkedLightning => (0.0, 900.0, 300.0),
            _ => (0.0, 0.0, 0.0),
        };
        let ticks: Ticks = match kind {
            CastKind::ClusterRockets => ANCS_TICKS,
            CastKind::Silence => ANSI_TICKS,
            CastKind::Blizzard => AHBZ_TICKS,
            _ => NO_TICKS,
        };
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        // A base row with no data column (`&[]`) has no number to fall back on: 0 is read and the
        // cast arm refuses on it rather than filling the value in from a sheet this tree does not
        // ship (the checkpoint-47 reading, extended to the self-destruct's empty base row).
        let pick = |v: &[f32], l: i32| v.get(((l - 1).max(0) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.0);
        let levels = get("alev", 0).and_then(AbilValue::as_f64).map_or(base.0, |v| v as i32).max(1);
        let order = get("aord", 0).map(AbilValue::as_str).filter(|s| !s.is_empty()).unwrap_or_else(|| kind.order().to_owned());
        let missile_speed = get("amsp", 0).and_then(AbilValue::as_f64).map(|v| v as f32);
        let levels = (1..=levels)
            .map(|l| {
                let targets = get("atar", l).map(AbilValue::as_str).unwrap_or_else(|| base.7.to_owned());
                let buff = get("abuf", l).map(AbilValue::as_str).unwrap_or_else(|| base.8.to_owned());
                let buff = buff.split(',').next().unwrap_or("").trim().to_owned();
                let summon = get("Uin4", l)
                    .map(AbilValue::as_str)
                    .map(|text| text.trim().to_owned())
                    .filter(|text| text.len() == 4)
                    .map(|text| type_id(&text))
                    .unwrap_or(0);
                // FOUNDATION checkpoint 45: a field an ability base does not carry is not read at
                // all (`""`), and a field the map row leaves alone takes the base row's number.
                let x = |f: &str, d: f32| if f.is_empty() { 0.0 } else { num(f, l, d) };
                CastLevel {
                    data_a: if fa.is_empty() { 0.0 } else { num(fa, l, pick(base.1, l)) },
                    data_b: if fb.is_empty() { 0.0 } else { num(fb, l, pick(base.2, l)) },
                    dur: num("adur", l, base.3),
                    hero_dur: num("ahdu", l, base.4),
                    cost: num("amcs", l, base.5),
                    range: num("aran", l, base.6),
                    targets: targets.split(',').map(|w| w.trim().to_owned()).filter(|w| !w.is_empty()).collect(),
                    buff: if buff.len() == 4 { type_id(&buff) } else { 0 },
                    area: num("aare", l, base.9),
                    impact_delay: num("Uin3", l, 0.0),
                    summon,
                    max_damage: num("Ucs2", l, wave_max),
                    distance: num("Ucs3", l, wave_distance),
                    final_area: num("Ucs4", l, wave_final),
                    max_total: x(ids.4, ex.4),
                    max_targets: x(ids.3, ex.3),
                    jumps: x(ids.5, ex.5),
                    jump_reduction: x(ids.6, ex.6),
                    armor_cut: x(ids.0, ex.0),
                    tick: x(ids.1, ex.1),
                    tick_interval: x(ids.2, ex.2),
                    damage_fraction: x(ids.7, ex.7),
                    stun_duration: x(ids.8, ex.8),
                    move_speed_slow: x(ids.9, ex.9),
                    // FOUNDATION checkpoint 48: the self-destruct's four other numbers, read from
                    // the row's own `Dda`/`Sds1` fields. No other base carries them, so a row that
                    // writes none reads 0 - and a self-destruct row that leaves one out refuses at
                    // the cast arm instead of being filled in from a sheet this tree does not ship.
                    full_radius: num("Dda1", l, 0.0),
                    partial_radius: num("Dda3", l, 0.0),
                    partial_damage: num("Dda4", l, 0.0),
                    // FOUNDATION checkpoint 52: the purge's immobilize window (`Prg4`, "Unit Pause
                    // Duration"). No other base carries it, so a row that writes none reads 0.
                    pause: num("Prg4", l, 0.0),
                    // FOUNDATION checkpoint 52: a blizzard's other two damage terms and its wave
                    // cap. A row that writes none reads 0 (the shape the two cast rows have).
                    wave_damage: num("Hbz2", l, 0.0),
                    wave_dot: num("Hbz5", l, 0.0),
                    // FOUNDATION checkpoint 55: the per-wave budget `Hbz6` for a blizzard and the
                    // per-interval budget `Ncs4` for a cluster rockets ("shared damage budget per
                    // interval ... capped after rounding"); the base's 105 is the `ANcs` row's own.
                    max_wave_damage: match kind {
                        CastKind::ClusterRockets => num("Ncs4", l, 105.0),
                        _ => num("Hbz6", l, 0.0),
                    },
                    // FOUNDATION checkpoint 55: the structure factor, one column with two bases - a
                    // self-destruct's `Sds1` (0 = unstated, which the arm refuses on a building) and a
                    // blizzard's `Hbz4` / a cluster rockets' `Ncs5` (both **multipliers**: 0 means
                    // "no damage to a building", the base `ANcs` value is 1).
                    building_factor: match kind {
                        CastKind::SelfDestruct => num("Sds1", l, 0.0),
                        CastKind::ClusterRockets => num("Ncs5", l, 1.0),
                        _ => num("Hbz4", l, 0.0),
                    },
                    // FOUNDATION checkpoint 55: the periodic-cast numbers - the interval (`Ncs2`, or
                    // the ability's own cast time `acas` for a blizzard), the sequence window
                    // (`Ncs6`), the wave count (`Hbz1`) and the two signed speed fractions
                    // (`Nsi3`/`Nsi4`).
                    interval: if ticks.0.is_empty() { 0.0 } else { num(ticks.0, l, ticks.5) },
                    sequence: if ticks.1.is_empty() { 0.0 } else { num(ticks.1, l, ticks.6) },
                    waves: if ticks.2.is_empty() { 0.0 } else { num(ticks.2, l, 0.0) },
                    move_speed_delta: if ticks.3.is_empty() { 0.0 } else { num(ticks.3, l, 0.0) },
                    attack_speed_delta: if ticks.4.is_empty() { 0.0 } else { num(ticks.4, l, 0.0) },
                }
            })
            .collect();
        out.insert(type_id(id), CastSpec { kind, order, missile_speed, levels });
    }
    out
}

/// FOUNDATION checkpoint 27: every `war3map.w3a` row on the `AEme` base (`crate::spell::MORPH_BASE`),
/// by ability id, as the layer's [`crate::spell::MorphSpec`].
///
/// The two forms are `Eme1@level`/`Emeu@level` (the object editor's "Data - Alternate Form Unit"/"Data
/// - Normal Form Unit" pair), the duration is `ahdu@level` ("Duration - Hero", 0 = until re-used),
/// the take-off hold is `adur@level` ("Duration - Normal": how long the unit stands before the swap,
/// not how long the morph lasts) and the cost is `amcs@level`. See the checkpoint-27 block in
/// `docs/engine-external-evidence.md`.
pub(crate) fn spell_morphs(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::MorphSpec> {
    use crate::spell::{type_id, MorphLevel, MorphSpec, MORPH_BASE, MORPH_ORDER};
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != MORPH_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        let level_count = get("alev", 0).and_then(AbilValue::as_f64).map_or(1, |v| v as i32).max(1);
        let order = get("aord", 0).map(AbilValue::as_str).filter(|s| !s.is_empty()).unwrap_or_else(|| MORPH_ORDER.to_owned());
        let levels = (1..=level_count)
            .map(|l| {
                // A form field is a four-character unit rawcode; anything else is 0 (no form) and the
                // layer refuses the cast rather than guessing a type.
                let form = |f: &str| {
                    get(f, l)
                        .map(AbilValue::as_str)
                        .map(|text| text.trim().to_owned())
                        .filter(|text| text.len() == 4)
                        .map(|text| type_id(&text))
                        .unwrap_or(0)
                };
                MorphLevel {
                    normal: form("Emeu"),
                    alternate: form("Eme1"),
                    duration: num("ahdu", l, 0.0),
                    take_off: num("adur", l, 0.0),
                    cost: num("amcs", l, 0.0),
                }
            })
            .collect();
        out.insert(type_id(id), MorphSpec { order, levels });
    }
    out
}

/// FOUNDATION checkpoint 27: the own `uabi` of every unit type an `AEme` row names, at level 1 -
/// what a unit of that type starts with (`spell::tests::sample_world` reads a type the same way).
/// A type the map's `war3map.w3u` does not define is left out, so a morph to it is unmodelled.
pub(crate) fn spell_morph_forms(units: &UnitFields, morphs: &BTreeMap<i32, crate::spell::MorphSpec>) -> BTreeMap<i32, BTreeMap<i32, i32>> {
    use crate::spell::{rawcode, type_id};
    let mut out: BTreeMap<i32, BTreeMap<i32, i32>> = BTreeMap::new();
    for spec in morphs.values() {
        for level in &spec.levels {
            for form in [level.normal, level.alternate] {
                if form == 0 || out.contains_key(&form) {
                    continue;
                }
                let Some(fields) = units.get(&rawcode(form)) else { continue };
                let Some(FieldValue::Str(text)) = fields.get("uabi") else { continue };
                let abilities = text
                    .split(',')
                    .map(str::trim)
                    .filter(|entry| !entry.is_empty())
                    .map(|entry| (type_id(entry), 1))
                    .collect();
                out.insert(form, abilities);
            }
        }
    }
    out
}

pub(crate) type DataSkillTables = (
    BTreeMap<String, Vec<DataHit>>,
    BTreeMap<String, Vec<DataAura>>,
    BTreeMap<String, Vec<(String, DataAuraExtent, f64)>>,
    BTreeMap<String, (i64, f64)>,
);

/// FOUNDATION checkpoint 31: every `war3map.w3a` `Absk` row (the engine's Berserk), by id.
///
/// Field ids are `bsk1` (movement speed), `bsk2` (attack speed) and `bsk3` (damage taken); the
/// vendored 1.31 JASS hints name all three (`ABILITY_RLF_MOVEMENT_SPEED_INCREASE_BSK1`,
/// `..._ATTACK_SPEED_INCREASE_BSK2`, `..._DAMAGE_TAKEN_INCREASE`), and the base row's numbers are
/// `AbilityData.slk` `Absk` `DataA1` 0.2, `DataB1` 0.5, `DataC1` 0.5 with `Dur1`/`HeroDur1` 12 and
/// `BuffID1` `Bbsk` (the public mirror `theQuazz/wc3-devkit@d1d0ba87` this repository already cites,
/// fetched 2026-11-16). A map row that leaves a field alone takes the base value; every map row
/// that can be cast here writes `bsk1` and `bsk2` itself, so the base pair is a fallback rather than
/// a live path.
pub(crate) fn spell_berserks(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::BerserkSpec> {
    use crate::spell::{type_id, BerserkLevel, BerserkSpec, BERSERK_BASE, BERSERK_ORDER};
    // (levels, Dur, HeroDur, bsk1, bsk2, bsk3, BuffID)
    const BASE: (i32, f32, f32, f32, f32, f32, &str) = (1, 12.0, 12.0, 0.2, 0.5, 0.5, "Bbsk");
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != BERSERK_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        let levels = get("alev", 0).and_then(AbilValue::as_f64).map_or(BASE.0, |v| v as i32).max(1);
        let order = get("aord", 0).map(AbilValue::as_str).filter(|s| !s.is_empty()).unwrap_or_else(|| BERSERK_ORDER.to_owned());
        let buff = get("abuf", 1)
            .map(AbilValue::as_str)
            .map(|text| text.split(',').next().unwrap_or("").trim().to_owned())
            .map(|text| if text.len() == 4 { type_id(&text) } else { 0 })
            .unwrap_or_else(|| type_id(BASE.6));
        let rows = (1..=levels)
            .map(|l| BerserkLevel {
                move_speed: num("bsk1", l, BASE.3),
                attack_speed: num("bsk2", l, BASE.4),
                damage_taken: num("bsk3", l, BASE.5),
                dur: num("adur", l, BASE.1),
                hero_dur: num("ahdu", l, BASE.2),
            })
            .collect();
        out.insert(type_id(id), BerserkSpec { order, buff, levels: rows });
    }
    out
}

/// FOUNDATION checkpoint 47: every `war3map.w3a` row on the **Bash** base (`AHbh`) by ability id, as
/// the layer's [`crate::spell::BashSpec`].
///
/// The four fields are the ones Warsmash's `generalPassives.json` entry for `AHbh` reads (`DataA` the
/// chance, `DataB` the damage multiplier, `DataC` the damage bonus, and the ability's own duration
/// for the stun), and the RLF names in the map's own `common.j` say the same: `Hbh1`
/// `CHANCE_TO_BASH` :8021, `Hbh2` `DAMAGE_MULTIPLIER_HBH2` :8026, `Hbh3` `DAMAGE_BONUS_HBH3` :8031.
/// A row the map leaves alone takes 0 for every number, so a row with no chance never procs and a
/// row with no duration never stuns - both refused by the write rather than filled in.
pub(crate) fn spell_bashes(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::BashSpec> {
    use crate::spell::{type_id, BashSpec, BASH_BASE};
    // FOUNDATION checkpoint 50: a `war3map.w3a` row stores only what it **modifies** over its base
    // (`docs/engine-external-evidence.md`, Step43: "A904 has base `AId1` and `Idef` level 1 = 0" -
    // the map writes modifications, not rows). Over checkpoints 47-49 every unlisted field was read
    // as 0, which made a row like `A07E` (`Hbh3` 172,500 and no `Hbh1`) a row that never procs and
    // `A0CX` (`Hbh1` 50, `adur` 0.5) a "pure stun" - while the base row it inherits carries
    // `DataA1` 20, `DataB1` 0, `DataC1` 25, `Dur1` 2 and `HeroDur1` 1 (CASC `AbilityData.slk`
    // `AHbh`, the registered mirror `engine-external:ability-data-rows`), i.e. a fifth of the swings
    // add 25 damage. The four numbers are therefore resolved base-then-row, the way
    // [`spell_berserks`] already resolves its `bsk*` fields.
    const BASE_CHANCE: f32 = 20.0;
    const BASE_MULTIPLIER: f32 = 0.0;
    const BASE_BONUS: f32 = 25.0;
    const BASE_DURATION: f32 = 2.0;
    const BASE_HERO_DURATION: f32 = 1.0;
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != BASH_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        out.insert(
            type_id(id),
            BashSpec {
                chance: num("Hbh1", 1, BASE_CHANCE),
                multiplier: num("Hbh2", 1, BASE_MULTIPLIER),
                bonus: num("Hbh3", 1, BASE_BONUS),
                duration: num("adur", 1, BASE_DURATION),
                hero_duration: num("ahdu", 1, BASE_HERO_DURATION),
            },
        );
    }
    out
}

/// FOUNDATION checkpoint 47: every `war3map.w3a` row on the **Phoenix Fire** base (`Apxf`) by ability
/// id, as the layer's [`crate::spell::PhoenixFireSpec`].
///
/// The fields are the ones Warsmash's `CAbilityPhoenixFire` reads: `pxf1` initial damage, `pxf2`
/// damage per second, `aare` the area it fires in, `acdn` the cooldown between volleys and
/// `adur`/`ahdu` its duration. A row the map leaves alone takes 0.
pub(crate) fn spell_phoenix_fires(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::PhoenixFireSpec> {
    use crate::spell::{type_id, PhoenixFireSpec, PHOENIX_FIRE_BASE};
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != PHOENIX_FIRE_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32| get(f, l).and_then(AbilValue::as_f64).map_or(0.0, |v| v as f32);
        out.insert(
            type_id(id),
            PhoenixFireSpec {
                initial_damage: num("pxf1", 1),
                damage_per_second: num("pxf2", 1),
                radius: num("aare", 1),
                cooldown: num("acdn", 1),
                duration: num("adur", 1),
            },
        );
    }
    out
}

/// FOUNDATION checkpoint 50: every `war3map.w3a` row on the **orb** base (`AIcb`) by ability id, as
/// the layer's [`crate::spell::OrbSpec`].
///
/// The three numbers are the ones the field test and the JASS name agree on - `Idic` "damage",
/// `Iarp` `ABILITY_ILF_ARMOR_PENALTY_IARP`, `adur`/`ahdu` the debuff's duration - and, like
/// [`spell_bashes`], they are resolved base-then-row (the base row's `DataA1` 5, `DataB1` 5,
/// `Dur1` 5, `HeroDur1` 5), because a `war3map.w3a` entry stores only its modifications. The map's
/// five rows all write `Idic` 0 and `Iarp` 20/40/60/70 with a 20 or 200 second duration.
///
/// `Iob5` (attack index) is read nowhere: it selects which of the unit's attacks carries the orb,
/// and every carrier here has one attack. A row whose `alev` puts the numbers on more than one
/// level is still read at level 1, the reading every other per-row table takes.
pub(crate) fn spell_orbs(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::OrbSpec> {
    use crate::spell::{type_id, OrbSpec, ORB_BASE};
    const BASE_DAMAGE: f32 = 5.0;
    const BASE_ARMOR: f32 = 5.0;
    const BASE_DURATION: f32 = 5.0;
    const BASE_HERO_DURATION: f32 = 5.0;
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != ORB_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        out.insert(
            type_id(id),
            OrbSpec {
                damage: num("Idic", 1, BASE_DAMAGE),
                armor: num("Iarp", 1, BASE_ARMOR),
                duration: num("adur", 1, BASE_DURATION),
                hero_duration: num("ahdu", 1, BASE_HERO_DURATION),
            },
        );
    }
    out
}

/// FOUNDATION checkpoint 31: the aura rows a script dummy may carry, by id.
///
/// The map builds its aura carriers out of `AOae` rows: a `h0F5` dummy at a point, an `AOae` row
/// written onto it, then a `UnitApplyTimedLife` (`:23556-:23558` `A0SK`, `:25216-:25218` `A0CH`,
/// `:20659-:20661` `A0IA`, `:35187-:35189` `A14Z`, `:12759-:12762` `A0GF`, `:55213-:55215` `A0BN`,
/// `:7766-:7768` `A06N`, `:64055-:64058` and `:64069-:64072` `A0GL`, `:23485-:23487` `A141`). What
/// such a row is, is `AOae` (Endurance Aura): `Oae1` movement speed, `Oae2` attack speed (the
/// wurstlang object-editing ref this repository already cites for the pair) and `aare` its area.
/// Most of the map's carriers are `Oae1`-negative rows targeting enemies (`atar` `air,enemies,ground`),
/// i.e. an area movement slow.
///
/// Admission is the base's own payload, one number per row, and what it refuses stays refused rather
/// than approximated:
///
/// * the base must be `AOae`, `AHad`, `ACac` (checkpoints 31, 38, 46) or, from FOUNDATION checkpoint
///   54, `AUau`/`AHab` - the five bases whose payload is a number this port already reads elsewhere
///   (`Oae1` the `spell_aura_move` slow, `Oae2` the attack-speed term of the carrier's swing and the
///   army's cadence, `Had1` the lane's armour sum, `Cac1` the `episode::data` damage fraction,
///   `Uau2`/`Hab1` the life and mana regeneration of a pool the port keeps);
/// * an `AOae` row is either an **enemy** movement slow (`Oae1` negative, `Oae2` 0, `atar` naming
///   `enemies`) or a **friendly** attack-speed aura (`Oae1` 0, `Oae2` positive, `atar` naming
///   `friend` or `self`). A row with both terms, or with a friendly *movement* term, needs a channel
///   the port has not priced and keeps refusing;
/// * `atar` must name `enemies` for the movement and armour bases (an enemy-side slow / armour cut).
///   For `ACac`, `AUau` and `AHab` it must name `friend` or `self`: those rows are the **carrier's
///   own side's**, and a negative `Cac1` on `enemies` is a reduction of a side's damage the port
///   computes nothing for (a lane row's own attack is no number here), just as an enemy-side
///   regeneration row is not a pool either side keeps here;
/// * an `ACac`/`AUau`/`AHab` row must be single-level (no level-2 field) and write a non-zero number
///   at level 1: the port prices a dummy's row at the level `UnitAddAbility` gave it, and a
///   multi-level row would need every level's number carried. The map's admitted `Cac1` rows are the
///   0.2-0.5 buffs (`A0QD` 0.2/825 is the one a handler writes, `:52711`); its flat-number rows
///   (`A0NL` 10000-15000, `A0O6` 5000) are excluded by that shape and its enemy rows (`A0Q1`,
///   `A13G`) by the target words;
/// * an `AUau` row's movement term (`Uau1`, `ABILITY_RLF_MOVEMENT_SPEED_INCREASE_PERCENT_UAU1`) must
///   be 0, and its `Uau2` (`ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT`) positive: the map's one
///   admitted row is `A10K` (`Uau1` 0, `Uau2` 2.0, `aare` 800, `atar` `air,invulnerable,organic,self,
///   ground,vulnerable,friend`). An `AHab` row's payload is `Hab1`
///   (`ABILITY_RLF_MANA_REGENERATION_INCREASE`), positive on the map's one admitted row `A10M`
///   (1.75). Both field names are the vendored 1.31 JASS hints (`scratch/cp31/common.lua`).
///
/// The radius is `aare` at level 1, else the base row's `Area1` 900 (four of the map's carrier rows
/// leave `aare` alone). The buff id is `abuf`, else the base `BOae`.
///
/// FOUNDATION checkpoint 38: the same test admits an `AHad` row - `Had1` non-zero (the map's five
/// rows are all negative: -10 to -20), `atar` naming `enemies`. The channels are disjoint by base,
/// so an admitted row carries exactly one of the payloads.
pub(crate) fn spell_dummy_auras(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::AuraSpec> {
    use crate::spell::{
        type_id, ARMOR_AURA_BASE, AuraSpec, AURA_BASE, COMMAND_AURA_BASE, LIFE_AURA_FIELD,
        LIFE_AURA_MOVE_FIELD, LIFE_REGEN_AURA_BASE, MANA_AURA_FIELD, MANA_REGEN_AURA_BASE,
    };
    const BASE_AREA: f32 = 900.0;
    const BASE_MOVE: f32 = 0.1;
    const BASE_BUFF: &str = "BOae";
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        // The row's payload, and whether the shape is the carrier's own side or its enemies'.
        let (mut move_speed, mut attack_speed, mut armor, mut damage, mut life_regen, mut mana_regen, mut friendly) =
            (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, false);
        match original.as_str() {
            ARMOR_AURA_BASE => {
                // `Had1` is the row's whole payload; a row that writes none has no armour term to land
                // and is refused instead of being admitted as a no-op aura.
                armor = num("Had1", 1, 0.0);
                if armor == 0.0 {
                    continue;
                }
            }
            COMMAND_AURA_BASE => {
                // FOUNDATION checkpoint 46: `Cac1` is the row's whole payload on the carrier's own side.
                // A multi-level row (`Cac1@2`, or the `Ear*` fields the map's levelled rows carry) would
                // need every level's number, so it stays out rather than being priced at level 1.
                if get("Cac1", 2).is_some() || fields.keys().any(|(f, _)| f.starts_with("Ear")) {
                    continue;
                }
                damage = num("Cac1", 1, 0.0);
                if damage == 0.0 {
                    continue;
                }
                friendly = true;
            }
            LIFE_REGEN_AURA_BASE => {
                // FOUNDATION checkpoint 54: a friendly life-regeneration aura. A movement term would
                // need a friendly movement channel the port has not priced, and a second level would
                // need its own number (the single-level rule the `ACac` arm above records).
                if num(LIFE_AURA_MOVE_FIELD, 1, 0.0) != 0.0 || get(LIFE_AURA_FIELD, 2).is_some() {
                    continue;
                }
                life_regen = num(LIFE_AURA_FIELD, 1, 0.0);
                if life_regen <= 0.0 {
                    continue;
                }
                friendly = true;
            }
            MANA_REGEN_AURA_BASE => {
                // FOUNDATION checkpoint 54: a friendly mana-regeneration aura, single-level.
                if get(MANA_AURA_FIELD, 2).is_some() {
                    continue;
                }
                mana_regen = num(MANA_AURA_FIELD, 1, 0.0);
                if mana_regen <= 0.0 {
                    continue;
                }
                friendly = true;
            }
            AURA_BASE => {
                move_speed = num("Oae1", 1, BASE_MOVE);
                attack_speed = num("Oae2", 1, 0.0);
                if move_speed < 0.0 && attack_speed == 0.0 {
                    // The enemy movement slow checkpoints 31-52 admitted.
                } else if move_speed == 0.0 && attack_speed > 0.0 {
                    // FOUNDATION checkpoint 54: a friendly attack-speed aura. A **self-only** row
                    // (`atar` names `self` and no `friend`) is `spell_self_auras`' business - it
                    // reaches nothing but the carrier and the carrier's own swing prices it - so it
                    // stays out of this table rather than being emitted as an area as well.
                    if !get("atar", 1).map(AbilValue::as_str).unwrap_or_default().contains("friend") {
                        continue;
                    }
                    friendly = true;
                } else {
                    continue;
                }
            }
            _ => continue,
        }
        // FOUNDATION checkpoint 54: an `AUau`/`AHab` row that writes no `atar` takes its base row's
        // `targs1` (`air,ground,friend,self,vuln,invu` - the `AbilityData.slk` rows
        // `engine-external:ability-data-rows` registers), the base-then-row reading the checkpoint-31
        // `bsk*`/`Oae*` fallbacks already take. The map's `A10M` is exactly that row.
        const REGEN_BASE_TARGETS: &str = "air,ground,friend,self,vuln,invu";
        let own_targets = get("atar", 1).map(AbilValue::as_str).unwrap_or_default();
        let targets = if own_targets.is_empty()
            && (original == LIFE_REGEN_AURA_BASE || original == MANA_REGEN_AURA_BASE)
        {
            REGEN_BASE_TARGETS.to_owned()
        } else {
            own_targets
        };
        let sided = if friendly {
            targets.contains("friend") || targets.contains("self")
        } else {
            targets.contains("enemies")
        };
        if !sided {
            continue;
        }
        let buff = get("abuf", 1)
            .map(AbilValue::as_str)
            .map(|text| text.split(',').next().unwrap_or("").trim().to_owned())
            .map(|text| if text.len() == 4 { type_id(&text) } else { type_id(BASE_BUFF) })
            .unwrap_or_else(|| type_id(BASE_BUFF));
        out.insert(
            type_id(id),
            AuraSpec {
                radius: num("aare", 1, BASE_AREA),
                move_speed,
                attack_speed,
                buff,
                armor,
                damage,
                life_regen,
                mana_regen,
            },
        );
    }
    out
}

/// FOUNDATION checkpoint 52: every `war3map.w3a` `AOae` row whose only payload is an
/// **attack-speed gain on the carrier itself**, by ability id, as `Oae2` per level.
///
/// `Oae1` (movement) must be 0 and at least one level must write a positive `Oae2`; `atar` must name
/// `self` and neither `friend` nor `player`/`allied` (the aura reaches nothing but the carrier, so
/// the port prices it on the carrier's own swing and nowhere else). The map's shape is `A1CU`
/// (`h0CP`'s row: `Oae1` 0, `Oae2` 0.07 per level over 6 levels, `aare` 1, `atar`
/// "air,invulnerable,self,ground"). Sources: `engine-external:endurance-aura-self`.
pub(crate) fn spell_self_auras(abilities: &AbilTable) -> BTreeMap<i32, Vec<f32>> {
    use crate::spell::{type_id, AURA_BASE};
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != AURA_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        let levels = get("alev", 0).and_then(AbilValue::as_f64).map_or(1, |v| v as i32).max(1);
        let targets = get("atar", 1).map(AbilValue::as_str).unwrap_or_default();
        if !targets.contains("self")
            || targets.contains("friend")
            || targets.contains("player")
            || targets.contains("allied")
        {
            continue;
        }
        let rows: Vec<f32> = (1..=levels)
            .map(|l| {
                if num("Oae1", l, 0.1) != 0.0 {
                    0.0
                } else {
                    num("Oae2", l, 0.0)
                }
            })
            .collect();
        // Every level must be the shape: a movement term on any level is a different aura.
        if rows.iter().any(|v| *v <= 0.0) {
            continue;
        }
        out.insert(type_id(id), rows);
    }
    out
}

/// FOUNDATION checkpoint 52: every `war3map.w3a` row that is **stat-free** - a base `AId1` row whose
/// every level writes `Idef` 0 (the stock "Item Defense Bonus" value) and whose remaining fields are
/// attachment art. Such a row changes no number wherever it sits, which is the reading checkpoint 34
/// gave a kit made of nothing else and checkpoint 40 gave a row beside an active.
pub(crate) fn spell_noop_rows(abilities: &AbilTable) -> BTreeSet<i32> {
    use crate::spell::type_id;
    let mut out = BTreeSet::new();
    for (id, (base, fields)) in abilities {
        if base != "AId1" {
            continue;
        }
        let stat_free = fields
            .iter()
            .all(|((field, _), value)| field != "Idef" || matches!(value, AbilValue::Int(0) | AbilValue::Real(0.0)));
        if stat_free {
            out.insert(type_id(id));
        }
    }
    out
}

/// FOUNDATION checkpoint 34: dummy types whose kit carries only **stat-free** rows - type -> the
/// rows, at level 1.
///
/// The map's visual-effect dummies carry an `AId1` row (the stock "Item Defense Bonus" item skill,
/// CASC 3.0.1.24371 `AbilityData.slk` Y617: one level, `DataA1` the defense bonus) whose every
/// level's `Idef` is **0** and whose remaining fields are attachment art (`atat` the model path,
/// `ata0`/`ata1` the attachment points, `atac` the count). A row with no number in it does not
/// change the unit: its only effect field is the defense bonus, and that is the stock value. The
/// row exists to hang the art on the dummy, which is why the dummies carry it (`e0N6`'s `A106`
/// names `AZ-Ice-Zhendi3.mdx`, `e0EB`'s `A0X5` `YellowBolt.mdx`). A type whose kit is otherwise the
/// trivial pair (`Aloc`/`Avul`/`Amrf`) may be created with the rows recorded and read by nothing -
/// the same no-op reading the port's inert dummies get, with the art the port does not draw.
pub(crate) fn spell_noop_kits(
    units: &UnitFields,
    abilities: &AbilTable,
    parent_of: &dyn Fn(&str) -> Option<String>,
) -> BTreeMap<i32, Vec<i32>> {
    use crate::spell::type_id;
    let mut out = BTreeMap::new();
    for (raw, fields) in units {
        let Some(FieldValue::Str(uabi)) = fields.get("uabi") else { continue };
        let parent = parent_of(raw);
        let attacks_off = parent.as_deref().is_some_and(|p| match fields.get("uaen") {
            Some(FieldValue::Int(0)) => true,
            None => UNARMED_PARENTS.contains(&p),
            _ => false,
        });
        if !attacks_off {
            continue;
        }
        let mut kit = Vec::new();
        let mut rows = 0;
        let mut ok = true;
        for ability in uabi.split(',').map(str::trim) {
            match ability {
                "" | "Aloc" | "Avul" | "Amrf" => {}
                a => match abilities.get(a) {
                    Some((base, levels)) if base == "AId1" && levels.iter().all(|((field, _), value)| field != "Idef" || matches!(value, AbilValue::Int(0) | AbilValue::Real(0.0))) => {
                        kit.push(type_id(a));
                        rows += 1;
                    }
                    _ => ok = false,
                },
            }
        }
        if ok && rows > 0 {
            out.insert(type_id(raw), kit);
        }
    }
    out
}

/// FOUNDATION checkpoint 32: dummy types a handler may place even though their kit carries an
/// **order-only** active the port does not model (`crate::spell::ORDER_ONLY_BASES`): type -> the
/// rows, at level 1.
///
/// The map's `e01J` is the shape: `war3map.w3u` `uabi` `A0MN,A0TP,Aloc,Avul`, i.e. `A0MN` (an `AHtb`
/// storm bolt: `Htb1` 0 damage, `adur` 2.0/`ahdu` 1.0 stun) and `A0TP` (an `AUcs` carrion swarm:
/// `Ucs1` 6000 in `aare` 250, 1,050 long). Eight of the ten on-attack handlers that create it only
/// put it on the screen (`SetUnitScale`, `SetUnitFlyHeight`, `UnitApplyTimedLife`); `ioF` :55337 is
/// the one of them that orders it (`carrionswarm`, :55348).
///
/// A unit carrying an active does nothing until it is ordered - the shape checkpoint 31's `Amrf`
/// note already relies on - so the creation of one changes no number, and the *order* is what the
/// port must answer: every order for one of these rows is refused at the order arm instead of being
/// answered `false` (a cast the script would then believe had happened). Passive rows, and every
/// base outside [`crate::spell::ORDER_ONLY_BASES`], stay out of this table: an `AId1` armour bonus,
/// an `AIsx` attack-speed item or an `AHad` aura changes a number on creation.
pub(crate) fn spell_order_only_kits(
    units: &UnitFields,
    abilities: &AbilTable,
    casts: &BTreeMap<i32, crate::spell::CastSpec>,
    auras: &BTreeMap<i32, crate::spell::AuraSpec>,
    parent_of: &dyn Fn(&str) -> Option<String>,
) -> BTreeMap<i32, Vec<i32>> {
    use crate::spell::{type_id, ORDER_ONLY_BASES};
    let mut out = BTreeMap::new();
    for (raw, fields) in units {
        let Some(FieldValue::Str(uabi)) = fields.get("uabi") else { continue };
        let parent = parent_of(raw);
        let attacks_off = parent.as_deref().is_some_and(|p| match fields.get("uaen") {
            Some(FieldValue::Int(0)) => true,
            None => UNARMED_PARENTS.contains(&p),
            _ => false,
        });
        if !attacks_off {
            continue;
        }
        let mut kit = Vec::new();
        let mut ok = true;
        let mut order_only = false;
        for ability in uabi.split(',').map(str::trim) {
            match ability {
                "" | "Aloc" | "Avul" | "Amrf" => {}
                a if casts.contains_key(&type_id(a)) || auras.contains_key(&type_id(a)) => kit.push(type_id(a)),
                a if abilities.get(a).is_some_and(|(base, _)| ORDER_ONLY_BASES.iter().any(|pair| pair.0 == base.as_str())) => {
                    kit.push(type_id(a));
                    order_only = true;
                }
                // FOUNDATION checkpoint 40: a **stat-free** `AId1` row is inert wherever it sits, not
                // only in a kit made of nothing else (checkpoint 34's `spell_noop_kits`). Its every
                // level writes `Idef` 0 and the attachment art the dummy hangs on itself, so the row
                // changes no number the port holds - the same reading that let checkpoint 34 admit
                // such a kit whole. This is what admits `e099` (`A097` an `AHbz` Blizzard plus
                // `A0ZQ`), the mixed kit checkpoint 39 recorded as staying out.
                a if abilities.get(a).is_some_and(|(base, levels)| {
                    base == "AId1" && levels.iter().all(|((field, _), value)| field != "Idef" || matches!(value, AbilValue::Int(0) | AbilValue::Real(0.0)))
                }) => kit.push(type_id(a)),
                _ => ok = false,
            }
        }
        if ok && order_only {
            out.insert(type_id(raw), kit);
        }
    }
    out
}

/// FOUNDATION checkpoint 32: the order string of every [`crate::spell::ORDER_ONLY_BASES`] row the
/// map defines, by ability id.
///
/// The row's own `aord` when it writes one, else the base's order (`thunderbolt` for `AHtb`,
/// `carrionswarm` for `AUcs`, both [`crate::spell::ORDER_ONLY_BASES`]'s second element). Only the
/// order name is taken: what the cast would do is exactly what the port refuses to model, so a name
/// this map cannot produce by either route stays out and the order keeps the ordinary `false`.
pub(crate) fn spell_order_only_rows(abilities: &AbilTable) -> BTreeMap<i32, String> {
    use crate::spell::{type_id, ORDER_ONLY_BASES};
    let mut out = BTreeMap::new();
    for (id, (base, rows)) in abilities {
        let Some((_, order)) = ORDER_ONLY_BASES.iter().find(|pair| pair.0 == base.as_str()) else { continue };
        let name = rows
            .get(&("aord".to_owned(), 0))
            .map(AbilValue::as_str)
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| (*order).to_owned());
        out.insert(type_id(id), name);
    }
    out
}

pub(crate) fn build_data_skills(units: &UnitFields, abilities: &AbilTable) -> DataSkillTables {
    let mut hits = BTreeMap::new();
    let mut auras = BTreeMap::new();
    let mut extents = BTreeMap::new();
    let mut multis: BTreeMap<String, (i64, f64)> = BTreeMap::new();
    for (raw, fields) in units {
        let abis = match fields.get("uabi") {
            Some(FieldValue::Str(text)) => text.clone(),
            Some(FieldValue::Int(value)) => value.to_string(),
            Some(FieldValue::Float(value)) => format!("{}", f64::from(*value)),
            None => String::new(),
        };
        let mut unit_hits = Vec::new();
        let mut unit_auras = Vec::new();
        let mut unit_extents = Vec::new();
        let mut unit_multis = Vec::new();
        for ability in abis.split(',').filter(|entry| !entry.is_empty()) {
            if let Some(hit) = data_hit(abilities, ability) {
                unit_hits.push(hit);
            }
            if let Some(aura) = data_aura(abilities, ability) {
                unit_auras.push(aura);
            }
            if let Some(extent) = data_aura_ext(abilities, ability) {
                unit_extents.push((ability.to_owned(), extent.0, extent.1));
            }
            if let Some(multi) = data_multi(abilities, ability) {
                unit_multis.push(multi);
            }
        }
        if !unit_hits.is_empty() {
            hits.insert(raw.clone(), unit_hits);
        }
        if !unit_auras.is_empty() {
            auras.insert(raw.clone(), unit_auras);
        }
        if !unit_extents.is_empty() {
            extents.insert(raw.clone(), unit_extents);
        }
        // Python's `max(mu, key=...)` returns the FIRST maximal row.
        let mut best: Option<(i64, f64)> = None;
        for candidate in unit_multis {
            if best.is_none_or(|current| candidate.0 > current.0) {
                best = Some(candidate);
            }
        }
        if let Some(best) = best {
            multis.insert(raw.clone(), best);
        }
    }
    (hits, auras, extents, multis)
}

pub(crate) fn data_hit(abilities: &AbilTable, ability: &str) -> Option<DataHit> {
    let (original, _) = abilities.get(ability)?;
    let (chance_field, mult_field, bonus_field) = match original.as_str() {
        "AHbh" => ("Hbh1", "Hbh2", "Hbh3"),
        "AOcr" => ("Ocr1", "Ocr2", "Ocr3"),
        _ => return None,
    };
    let chance = abil_value(abilities, ability, chance_field, 1)?.as_f64()?;
    let mult = abil_value(abilities, ability, mult_field, 1).and_then(AbilValue::as_f64);
    let bonus = abil_value(abilities, ability, bonus_field, 1).and_then(AbilValue::as_f64);
    if chance.is_nan() || (mult.unwrap_or(0.0) == 0.0 && bonus.unwrap_or(0.0) == 0.0) {
        return None;
    }
    Some(DataHit {
        chance: chance / 100.0,
        mult: if mult.is_some_and(|value| value > 1.0) {
            mult.unwrap()
        } else {
            1.0
        },
        bonus: bonus.unwrap_or(0.0),
    })
}

/// The armour delta an `AHad` aura applies at the carrier's current ability level.
pub(crate) fn aura_level_value(aura: &DataAura, level: u32) -> f64 {
    if aura.armor_levels.is_empty() {
        return aura.armor;
    }
    let index = (level as usize).saturating_sub(1).min(aura.armor_levels.len() - 1);
    aura.armor_levels[index]
}

pub(crate) fn aura_level_radius(aura: &DataAura, level: u32) -> f64 {
    if aura.radius_levels.is_empty() {
        return aura.radius;
    }
    let index = (level as usize).saturating_sub(1).min(aura.radius_levels.len() - 1);
    aura.radius_levels[index]
}

/// WC3 effective radius of an `AHad` aura: `aare` when specified, else WC3 base `900.0`.
pub(crate) fn aura_effective_radius(aura: &DataAura, level: u32) -> f64 {
    if !aura.effective_radius_levels.is_empty() {
        let index = (level as usize)
            .saturating_sub(1)
            .min(aura.effective_radius_levels.len() - 1);
        return aura.effective_radius_levels[index];
    }
    let compat = aura_level_radius(aura, level);
    if compat > 0.0 {
        compat
    } else {
        900.0
    }
}

fn first_buff_id(text: &str, default_raw: &str) -> i32 {
    let raw = text
        .split(',')
        .next()
        .unwrap_or("")
        .trim();
    if raw.len() == 4 {
        crate::spell::type_id(raw)
    } else {
        crate::spell::type_id(default_raw)
    }
}

fn parse_atar_classes(target: &str) -> (bool, bool, bool) {
    let mut requires_sapper = false;
    let mut excludes_sapper = false;
    let mut excludes_ancient = false;
    for raw_word in target.split(',') {
        match raw_word.trim() {
            "sapper" => requires_sapper = true,
            "nonsapper" => excludes_sapper = true,
            "nonancient" => excludes_ancient = true,
            _ => {}
        }
    }
    (requires_sapper, excludes_sapper, excludes_ancient)
}

pub(crate) fn data_aura(abilities: &AbilTable, ability: &str) -> Option<DataAura> {
    let (original, rows) = abilities.get(ability)?;
    if original != "AHad" {
        return None;
    }
    let mut armor_levels: Vec<f64> = Vec::new();
    let mut radius_levels: Vec<f64> = Vec::new();
    let mut effective_radius_levels: Vec<f64> = Vec::new();
    let mut fallback_aare = rows
        .get(&("aare".to_owned(), 1))
        .and_then(AbilValue::as_f64);
    for level in 1..=MAX_ABILITY_LEVEL {
        let Some(value) = rows.get(&("Had1".to_owned(), level)) else {
            continue;
        };
        let Some(armor) = value.as_f64() else { continue };
        armor_levels.push(armor);
        let raw_aare = rows
            .get(&("aare".to_owned(), level))
            .and_then(AbilValue::as_f64);
        if raw_aare.is_some() {
            fallback_aare = raw_aare;
        }
        radius_levels.push(raw_aare.unwrap_or(0.0));
        effective_radius_levels.push(raw_aare.or(fallback_aare).unwrap_or(900.0));
    }
    let armor = *armor_levels.first()?;
    if !armor_levels.iter().any(|&v| v < 0.0) || !data_aura_targets_enemies(abilities, ability) {
        return None;
    }
    let radius = *radius_levels.first().unwrap_or(&0.0);
    let buff = rows
        .get(&("abuf".to_owned(), 1))
        .map(AbilValue::as_str)
        .map(|s| first_buff_id(&s, "BHad"))
        .unwrap_or_else(|| crate::spell::type_id("BHad"));
    let target_str = rows
        .get(&("atar".to_owned(), 1))
        .map(AbilValue::as_str)
        .unwrap_or_default();
    let (requires_sapper, excludes_sapper, excludes_ancient) = parse_atar_classes(&target_str);
    Some(DataAura {
        ability: ability.to_owned(),
        armor,
        radius,
        armor_levels,
        radius_levels,
        buff,
        effective_radius_levels,
        requires_sapper,
        excludes_sapper,
        excludes_ancient,
    })
}

pub(crate) fn data_aura_targets_enemies(abilities: &AbilTable, ability: &str) -> bool {
    let Some((_, rows)) = abilities.get(ability) else {
        return false;
    };
    (1..=MAX_ABILITY_LEVEL).any(|level| {
        rows.get(&("atar".to_owned(), level))
            .map(AbilValue::as_str)
            .is_some_and(|target| target.contains("enemies"))
    })
}

/// Parse `atar` target-filter words into `(targets_enemies, self_only, not_self)`.
///
/// An omitted/empty `atar` inherits WC3's friendly aura default (`friend,self`), i.e.
/// `(false, false, false)`.
pub(crate) fn parse_atar_flags(target: &str) -> (bool, bool, bool) {
    if target.trim().is_empty() {
        return (false, false, false);
    }
    let mut targets_enemies = false;
    let mut has_self = false;
    let mut not_self = false;
    let mut has_ally = false;
    for raw_word in target.split(',') {
        match raw_word.trim() {
            "enemies" | "enemy" => targets_enemies = true,
            "self" => has_self = true,
            "notself" => not_self = true,
            "friend" | "player" | "allies" => has_ally = true,
            _ => {}
        }
    }
    let self_only = has_self && !has_ally && !targets_enemies;
    (targets_enemies, self_only, not_self)
}

/// `AOae` / `ACac` row at 1-based `level`: decodes `Oae1` (move speed), `Oae2` (attack speed),
/// `Cac1` (percent when `Ear4 == 0`, flat damage bonus when `Ear4 != 0`), `atar` filter flags,
/// and `aare` radius (defaulting to WC3's 900.0 base aura radius when omitted).
pub(crate) fn data_aura_ext_at_level(
    abilities: &AbilTable,
    ability: &str,
    level: i32,
) -> Option<(DataAuraExtent, f64)> {
    let (original, _) = abilities.get(ability)?;
    if original != "AOae" && original != "ACac" {
        return None;
    }
    let level_val = |field: &str| {
        abil_value(abilities, ability, field, level)
            .or_else(|| if level != 1 { abil_value(abilities, ability, field, 1) } else { None })
    };
    let attack_speed = level_val("Oae2")
        .and_then(AbilValue::as_f64)
        .unwrap_or(0.0);
    let movement_speed = level_val("Oae1")
        .and_then(AbilValue::as_f64)
        .unwrap_or(0.0);
    let cac1 = level_val("Cac1")
        .and_then(AbilValue::as_f64)
        .unwrap_or(0.0);
    let is_flat = level_val("Ear4")
        .and_then(AbilValue::as_f64)
        .unwrap_or(0.0)
        != 0.0;
    let (damage_taken, flat_damage) = if is_flat {
        (0.0, cac1)
    } else {
        (cac1, 0.0)
    };
    if attack_speed == 0.0 && movement_speed == 0.0 && damage_taken == 0.0 && flat_damage == 0.0 {
        return None;
    }
    let target = level_val("atar").map(AbilValue::as_str).unwrap_or_default();
    let (targets_enemies, self_only, not_self) = parse_atar_flags(&target);
    let (requires_sapper, excludes_sapper, excludes_ancient) = parse_atar_classes(&target);
    let default_buff = if original == "ACac" { "BCac" } else { "BOae" };
    let buff = level_val("abuf")
        .map(AbilValue::as_str)
        .map(|s| first_buff_id(&s, default_buff))
        .unwrap_or_else(|| crate::spell::type_id(default_buff));
    let radius = level_val("aare")
        .and_then(AbilValue::as_f64)
        .unwrap_or(900.0);
    Some((
        DataAuraExtent {
            movement_speed,
            attack_speed,
            damage_taken,
            flat_damage,
            targets_enemies,
            self_only,
            not_self,
            buff,
            requires_sapper,
            excludes_sapper,
            excludes_ancient,
        },
        radius,
    ))
}

/// All levels `1..=alev` of an `AOae` / `ACac` row (index `0` = level 1).
pub(crate) fn data_aura_ext_levels(
    abilities: &AbilTable,
    ability: &str,
) -> Option<Vec<(DataAuraExtent, f64)>> {
    let (original, fields) = abilities.get(ability)?;
    if original != "AOae" && original != "ACac" {
        return None;
    }
    let alev = abil_value(abilities, ability, "alev", 0)
        .and_then(AbilValue::as_f64)
        .map_or(1, |v| v as i32)
        .max(1);
    let max_seen = fields
        .keys()
        .map(|(_, lvl)| *lvl)
        .max()
        .unwrap_or(1)
        .max(alev)
        .min(MAX_ABILITY_LEVEL);
    let mut rows = Vec::with_capacity(max_seen as usize);
    let mut any_nonzero = false;
    for lvl in 1..=max_seen {
        if let Some(row) = data_aura_ext_at_level(abilities, ability, lvl) {
            any_nonzero = true;
            rows.push(row);
        } else {
            let target = abil_value(abilities, ability, "atar", lvl)
                .or_else(|| abil_value(abilities, ability, "atar", 1))
                .map(AbilValue::as_str)
                .unwrap_or_default();
            let (targets_enemies, self_only, not_self) = parse_atar_flags(&target);
            let (requires_sapper, excludes_sapper, excludes_ancient) = parse_atar_classes(&target);
            let default_buff = if original == "ACac" { "BCac" } else { "BOae" };
            let buff = abil_value(abilities, ability, "abuf", lvl)
                .or_else(|| abil_value(abilities, ability, "abuf", 1))
                .map(AbilValue::as_str)
                .map(|s| first_buff_id(&s, default_buff))
                .unwrap_or_else(|| crate::spell::type_id(default_buff));
            let radius = abil_value(abilities, ability, "aare", lvl)
                .or_else(|| abil_value(abilities, ability, "aare", 1))
                .and_then(AbilValue::as_f64)
                .unwrap_or(900.0);
            rows.push((
                DataAuraExtent {
                    targets_enemies,
                    self_only,
                    not_self,
                    buff,
                    requires_sapper,
                    excludes_sapper,
                    excludes_ancient,
                    ..DataAuraExtent::default()
                },
                radius,
            ));
        }
    }
    any_nonzero.then_some(rows)
}

/// `AOae` / `ACac` rows: the deltas [`DataAura`] has no field for. `AHad` rows stay in
/// [`data_aura`], which keeps the armour-only table the compat armour sum reads byte-identical.
pub(crate) fn data_aura_ext(abilities: &AbilTable, ability: &str) -> Option<(DataAuraExtent, f64)> {
    data_aura_ext_at_level(abilities, ability, 1)
}

/// Friendly `AHab` (Brilliance Aura, mana/s) or `AUau` (Unholy Aura, flat HP/s when `Uau3 == 0`)
/// row at level 1, excluding enemy-targeted rows and `GF`'s global enemy auras (`A0Z1..A0Z3`).
pub(crate) fn data_regen_aura(abilities: &AbilTable, ability: &str) -> Option<DataRegenAura> {
    if matches!(ability, "A0Z1" | "A0Z2" | "A0Z3") {
        return None;
    }
    let (original, _) = abilities.get(ability)?;
    if original != "AHab" && original != "AUau" {
        return None;
    }
    let target = abil_value(abilities, ability, "atar", 1)
        .map(AbilValue::as_str)
        .unwrap_or_default();
    let (targets_enemies, self_only, not_self) = parse_atar_flags(&target);
    if targets_enemies {
        return None;
    }
    let radius = abil_value(abilities, ability, "aare", 1)
        .and_then(AbilValue::as_f64)
        .unwrap_or(900.0);
    if original == "AHab" {
        let mana_regen = abil_value(abilities, ability, "Hab1", 1)
            .and_then(AbilValue::as_f64)
            .unwrap_or(0.0);
        if mana_regen <= 0.0 {
            return None;
        }
        Some(DataRegenAura {
            mana_regen,
            life_regen: 0.0,
            radius,
            self_only,
            not_self,
        })
    } else {
        let is_percent = abil_value(abilities, ability, "Uau3", 1)
            .and_then(AbilValue::as_f64)
            .unwrap_or(0.0)
            != 0.0;
        if is_percent {
            return None;
        }
        let life_regen = abil_value(abilities, ability, "Uau2", 1)
            .and_then(AbilValue::as_f64)
            .unwrap_or(0.0);
        if life_regen <= 0.0 {
            return None;
        }
        Some(DataRegenAura {
            mana_regen: 0.0,
            life_regen,
            radius,
            self_only,
            not_self,
        })
    }
}

/// Build per-unit friendly `AHab` / `AUau` regeneration auras from `war3map.w3u` `uabi`.
pub(crate) fn build_unit_regen_auras(
    units: &UnitFields,
    abilities: &AbilTable,
) -> BTreeMap<String, Vec<(String, DataRegenAura)>> {
    let mut out = BTreeMap::new();
    for (raw, fields) in units {
        let Some(FieldValue::Str(abis)) = fields.get("uabi") else {
            continue;
        };
        let mut rows = Vec::new();
        for ability in abis.split(',').map(str::trim).filter(|entry| !entry.is_empty()) {
            if let Some(aura) = data_regen_aura(abilities, ability) {
                rows.push((ability.to_owned(), aura));
            }
        }
        if !rows.is_empty() {
            out.insert(raw.clone(), rows);
        }
    }
    out
}

/// `build_data_skills`' sibling for the army body's **own engine damage abilities** (FOUNDATION
/// checkpoint 51): every unit row's `uabi` list, filtered to the bases [`ARMY_ABILITY_ROWS`] prices,
/// with the row's level-1 number, its damage type, its `atar` words, and the duration its channel runs.
///
/// Fail-closed in the same two ways the rest of the table is: a base the table does not price is
/// dropped, and a row that does not write its damage field is dropped rather than filled in from the
/// `AbilityData.slk` base (the base's 8/s and 4/s would be a guess about a body the map meant to
/// change). The only base number taken is the duration, and only when the row leaves `adur` alone -
/// the same base-then-row reading [`spell_bashes`]/[`spell_orbs`] take.
pub(crate) fn build_army_abilities(
    units: &UnitFields,
    abilities: &AbilTable,
) -> BTreeMap<String, Vec<ArmyAbilityHit>> {
    let mut out = BTreeMap::new();
    for (raw, fields) in units {
        let abis = match fields.get("uabi") {
            Some(FieldValue::Str(text)) => text.clone(),
            _ => continue,
        };
        let mut hits: Vec<ArmyAbilityHit> = Vec::new();
        for ability in abis.split(',').filter(|entry| !entry.is_empty()) {
            let Some(hit) = army_ability_hit(abilities, ability) else { continue };
            hits.push(hit);
        }
        if !hits.is_empty() {
            out.insert(raw.clone(), hits);
        }
    }
    out
}

/// One `uabi` row as an [`ArmyAbilityHit`], or `None` when the base is not priced or the row does not
/// carry a priceable number.
pub(crate) fn army_ability_hit(abilities: &AbilTable, ability: &str) -> Option<ArmyAbilityHit> {
    let (original, _) = abilities.get(ability)?;
    let row = ARMY_ABILITY_ROWS.iter().find(|row| row.base == original.as_str())?;
    let amount = abil_value(abilities, ability, row.amount_field, 1)
        .and_then(AbilValue::as_f64)?;
    // Base-then-row, like `spell_bashes`/`spell_orbs`: a `war3map.w3a` entry stores only its own
    // modifications, so a row that leaves `adur` alone inherits the base row's `Dur1`.
    let duration = abil_value(abilities, ability, "adur", 1)
        .and_then(AbilValue::as_f64)
        .unwrap_or(row.base_duration);
    let targets = abil_value(abilities, ability, "atar", 1)
        .map(AbilValue::as_str)
        .map(|words| {
            words
                .split(',')
                .map(str::trim)
                .filter(|word| !word.is_empty() && *word != "_")
                .map(str::to_owned)
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    let hit = ArmyAbilityHit {
        ability: ability.to_owned(),
        base: row.base,
        amount,
        damage: row.damage,
        interval: row.interval,
        duration,
        targets,
    };
    hit.is_priced().then_some(hit)
}

pub(crate) fn data_multi(abilities: &AbilTable, ability: &str) -> Option<(i64, f64)> {
    let (original, _) = abilities.get(ability)?;
    if original != "Aroc" {
        return None;
    }
    let targets = abil_value(abilities, ability, "Efk3", 1)?.as_f64()? as i64;
    let radius = abil_value(abilities, ability, "aare", 1)?.as_f64()?;
    if targets <= 0 || radius <= 0.0 {
        return None;
    }
    Some((targets, radius))
}

/// FOUNDATION checkpoint 44: script dummy types whose payload is their **own auto-attack**.
///
/// The map's armed `hrif` children are the shape: a `w3u` row over the `hrif` base that overrides
/// the weapon (`ua1b` 21,500-250,000, `ua1c` 0.17-1.85 s, `ua1r` 350-1,200, acquire up to 1,200) and
/// carries nothing but markers and stat rows, so a `CreateUnit` of one is a body that fights with
/// that weapon. `spell_dummy_kits`/`spell_order_only_kits`/`spell_noop_kits` all require `uaen` 0
/// (attacks *off*), which is exactly why these types kept refusing with `dummy <type> carries
/// abilities` over checkpoints 32-43; what they need is the other half of the model - the engine's
/// attack loop for a body the script creates.
///
/// A type is admitted only when **every** row it carries has a settled answer
/// ([`armed_row`], which is also the one reader the checkpoint-54 census report walks):
///
/// * `Aloc` (Locust: untargetable), `Avul` (Invulnerable) and `Amrf` (Crow Form) - markers, no
///   number (the reading `spell_inert` already takes);
/// * FOUNDATION checkpoint 54: `AInv` - the stock Inventory marker, whose base row carries no
///   per-level data at all ([`crate::spell::INVENTORY_ROW`]), and the port models no item state;
/// * a stat-free `AId1` row, every level's `Idef` 0 - the `spell_noop_kits` class (art only);
/// * an `AIsx` row with a readable `Isx1@1` - an attack-speed **fraction**, the same field the
///   lane's `attack_interval` already reads for `A0IW` (0.25) and `A0VI` (5.0); the dummy's
///   interval is `ua1c / (1 + Σ Isx1)`;
/// * an `AHad`/`AOae`/`AUau`/`AHab` row the port already models as a dummy aura (`dummy_auras`,
///   FOUNDATION checkpoints 31, 38, 46 and 54) - the carrier stands in it, and
///   [`crate::spell::Effect::Aura`] is the one reader;
/// * a row on an [`crate::spell::ORDER_ONLY_BASES`] base - inert until ordered, and every order
///   naming one is refused (checkpoint 32's rule, so the creation changes no number). Checkpoint 54
///   adds `Arsg`, the map's 71-row **trait button** base;
/// * FOUNDATION checkpoint 50: an `AHbh` **bash** row ([`crate::spell::BashSpec`]). The row's whole
///   payload rides on the carrier's own swing, which `EpisodeState::run_script_attackers` already
///   charges and rolls (`engine-external:bash`), so the swing's numbers are exactly the weapon's
///   plus that proc - nothing is left unstated by placing the body. A row with no chance never
///   procs and a row with no damage and no stun adds nothing, and both are still admitted because
///   the swing prices the same numbers the row holds;
/// * FOUNDATION checkpoint 50: an [`crate::spell::GHOST_BASE`]/[`crate::spell::PERMANENT_INVIS_BASE`]
///   row ([`crate::spell::AUTO_ACQUIRE_FIELD`] and the two morph/block booleans). The port models no
///   visibility state and no body of the map targets a script dummy, so the row's own numbers are
///   all it is; the one field the engine acts on here is `Gho1`, whether the body picks targets on
///   its own, which becomes [`crate::spell::ArmedDummy::auto_acquire`];
/// * FOUNDATION checkpoint 54: a row in the metamorphosis table (`AEme`, `MapData::morphs`). The
///   cast is one the port models (checkpoint 27) and refuses on a non-hero body
///   (`WorldHost::metamorphosis`), which is what every one of these types is; the map's `A14L` pairs
///   `h067` with `h0AF` and no site orders it on them, so placing the body changes no number.
///
/// Anything else (an `Aimp` impale the table does not price, an `Asds` self-destruct, an `Apxf`
/// phoenix fire, or a base the map's `war3map.w3a` does not define) is a payload the port cannot
/// state, so the type keeps refusing: placing it would drop a damage term, which is the one thing a
/// body admission must never do.
///
/// The weapon is resolved through the type's `w3u` parent chain ([`crate::unit::WeaponPolicy::ParentChain`],
/// the reading the lane bodies take since checkpoint 43), so an absent `ua1b`/`ua1c`/`ua1r` is the
/// parent's row rather than a sentinel. A type whose weapon still resolves without a positive damage,
/// cooldown or range is not an auto-attacker the port can price and stays out.
pub(crate) fn spell_armed_dummies(
    units: &UnitFields,
    abilities: &AbilTable,
    auras: &BTreeMap<i32, crate::spell::AuraSpec>,
    self_auras: &BTreeMap<i32, Vec<f32>>,
    bashes: &BTreeMap<i32, crate::spell::BashSpec>,
    orbs: &BTreeMap<i32, crate::spell::OrbSpec>,
    morphs: &BTreeMap<i32, crate::spell::MorphSpec>,
    weapon_of: &mut dyn FnMut(&str) -> Option<(i64, i64, i64, f64, f64)>,
    acquire_of: &dyn Fn(&str) -> Option<f32>,
    targets_of: &dyn Fn(&str) -> Option<Vec<String>>,
) -> BTreeMap<i32, crate::spell::ArmedDummy> {
    use crate::spell::type_id;
    let mut out = BTreeMap::new();
    for (raw, fields) in units {
        let Some(FieldValue::Str(uabi)) = fields.get("uabi") else { continue };
        // Attacks off is the inert-dummy classes' business, not this one's.
        if matches!(fields.get("uaen"), Some(FieldValue::Int(0))) {
            continue;
        }
        let Some((dmg, dice, sides, cd, range)) = weapon_of(raw) else { continue };
        if dmg <= 0 || cd <= 0.0 || range <= 0.0 {
            continue;
        }
        let acquire = acquire_of(raw).unwrap_or(range as f32);
        // Checkpoint 56: the weapon's own `targs1`. A type whose parent is outside the sixteen base
        // rows has no stated target list, so it keeps refusing instead of acquiring everything.
        let Some(targets) = targets_of(raw) else { continue };
        let mut kit = Vec::new();
        let mut attack_speed = 0.0f64;
        let mut auto_acquire = true;
        let mut ok = true;
        for ability in uabi.split(',').map(str::trim) {
            if ability.is_empty() {
                continue;
            }
            match armed_row(ability, abilities, auras, self_auras, bashes, orbs, morphs) {
                Ok(ArmedRow::Nothing) => {}
                Ok(ArmedRow::AutoAcquire(on)) => {
                    if !on {
                        auto_acquire = false;
                    }
                    kit.push(type_id(ability));
                }
                Ok(ArmedRow::AttackSpeed(bonus)) => {
                    attack_speed += bonus;
                    kit.push(type_id(ability));
                }
                Ok(ArmedRow::Modelled) => {
                    // Two orb rows on one body would need two independent effects, so a type
                    // carrying more than one keeps refusing (checkpoint 50).
                    if orbs.contains_key(&type_id(ability)) && kit.iter().any(|id| orbs.contains_key(id)) {
                        ok = false;
                    }
                    kit.push(type_id(ability));
                }
                Err(_) => ok = false,
            }
        }
        if ok {
            out.insert(
                type_id(raw),
                crate::spell::ArmedDummy {
                    dmg,
                    dice,
                    sides,
                    cd,
                    range,
                    acquire,
                    attack_speed: 1.0 + attack_speed,
                    auto_acquire,
                    abilities: kit,
                    targets,
                },
            );
        }
    }
    out
}

/// What one `uabi` row of a script-created body contributes to [`spell_armed_dummies`]'s kit.
///
/// The verdict is the function's whole point: a row that is not one of these answers `Err` with the
/// row and its base, so the checkpoint-54 census (`episode::tests::script_armed_cp54_report`) can
/// name the exact row that keeps a type out instead of only the type.
pub(crate) enum ArmedRow {
    /// A row with no number at all: `Aloc`/`Avul`/`Amrf`, the stock Inventory marker, a stat-free
    /// `AId1` row, or the engine's own Channel.
    Nothing,
    /// A visibility row, with the `Gho1` boolean the engine's own acquisition reads.
    AutoAcquire(bool),
    /// An `AIsx` row's `Isx1` attack-speed fraction.
    AttackSpeed(f64),
    /// A row the port models beside the swing: an aura, a bash, an orb or a metamorphosis pair.
    Modelled,
}

/// [`ArmedRow`] for one `uabi` row, or the reason it is not settled.
pub(crate) fn armed_row(
    ability: &str,
    abilities: &AbilTable,
    auras: &BTreeMap<i32, crate::spell::AuraSpec>,
    self_auras: &BTreeMap<i32, Vec<f32>>,
    bashes: &BTreeMap<i32, crate::spell::BashSpec>,
    orbs: &BTreeMap<i32, crate::spell::OrbSpec>,
    morphs: &BTreeMap<i32, crate::spell::MorphSpec>,
) -> Result<ArmedRow, String> {
    use crate::spell::{
        type_id, AUTO_ACQUIRE_FIELD, GHOST_BASE, INVENTORY_ROW, ORDER_ONLY_BASES,
        PERMANENT_INVIS_BASE,
    };
    let id = type_id(ability);
    let base = abilities.get(ability).map(|(base, _)| base.clone());
    match ability {
        "" | "Aloc" | "Avul" | "Amrf" => return Ok(ArmedRow::Nothing),
        // FOUNDATION checkpoint 54: the stock Inventory marker. `AInv` is not a `war3map.w3a` row
        // (no row of this map defines it), so it is matched by rawcode like `Agho` below.
        a if a == INVENTORY_ROW => return Ok(ArmedRow::Nothing),
        _ => {}
    }
    if auras.contains_key(&id) || self_auras.contains_key(&id) || bashes.contains_key(&id) || orbs.contains_key(&id) || morphs.contains_key(&id) {
        return Ok(ArmedRow::Modelled);
    }
    // FOUNDATION checkpoint 50: the two visibility bases. `Agho` is the stock code itself, so the
    // rawcode is matched as well as the base; the row's own level-1 `Gho1` decides whether the
    // engine picks targets for the body (else the base row's 1).
    if ability == GHOST_BASE
        || ability == PERMANENT_INVIS_BASE
        || base.as_deref().is_some_and(|base| base == GHOST_BASE || base == PERMANENT_INVIS_BASE)
    {
        let own = abilities
            .get(ability)
            .and_then(|(_, levels)| levels.get(&(AUTO_ACQUIRE_FIELD.to_owned(), 1)));
        let on = match own {
            Some(AbilValue::Int(v)) => *v != 0,
            Some(AbilValue::Real(v)) => *v != 0.0,
            Some(_) => return Err(format!("{ability} Gho1 is not a boolean")),
            None => true,
        };
        return Ok(ArmedRow::AutoAcquire(on));
    }
    match (&base, abilities.get(ability)) {
        (Some(base), Some((_, levels)))
            if base == "AId1"
                && levels.iter().all(|((field, _), value)| {
                    field != "Idef" || matches!(value, AbilValue::Int(0) | AbilValue::Real(0.0))
                }) =>
        {
            Ok(ArmedRow::Nothing)
        }
        (Some(base), _) if base == "AIsx" => match abil_value(abilities, ability, "Isx1", 1).and_then(AbilValue::as_f64) {
            Some(bonus) => Ok(ArmedRow::AttackSpeed(bonus)),
            None => Err(format!("{ability} ({base}) has no readable Isx1")),
        },
        (Some(base), _) if ORDER_ONLY_BASES.iter().any(|pair| pair.0 == base.as_str()) => Ok(ArmedRow::Modelled),
        (Some(base), _) => Err(format!("{ability} ({base}) is not priced")),
        (None, _) => Err(format!("{ability} (no w3a row) is not priced")),
    }
}
