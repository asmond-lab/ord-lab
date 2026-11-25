//! `war3map.w3q` upgrades, the MSF research cascades, and the start-level table.
//!
//! Faithful port of `ordr/upgrades.py`. Three readers of the shared object-mod container live in
//! this crate and they disagree on purpose: `objects::read_unit_fields` reads type-0 as
//! **unsigned** and decodes strings as latin-1, while this reader (like Python's `read_w3q`) reads
//! type-0 as **signed** and decodes as UTF-8 with replacement. The map's 22 negative `udup`
//! fields exist precisely to catch a shared helper, so nothing here is reused from `objects`.
//!
//! Unlike `read_unit_fields`, w3q entries are leveled: every modification carries
//! `(level, data_ptr)` words and is keyed by `(field_id, level)`. The dict is keyed by
//! `newid.rstrip(b"\0") or original`, so a four-NUL new id means "the original in place".
//!
//! The derived tables:
//!
//! * [`Ratx`] — the attack-damage upgrades (`gefN == "ratx"`), with `base`/`mod`/`max` and costs.
//! * [`UpgradeTable::applies`] — unit -> upgrades listed in its `upgr` field.
//! * [`UpgradeTable::researchers`] — upgrade -> units that list it in `ures`.
//! * [`UpgradeTable::cascades`] — the MSF function: on research finish of X, each listed child
//!   gets +1 level.
//! * [`UpgradeTable::start_levels`] — upgrades the map grants at creation.

use std::collections::BTreeMap;
use std::fmt;

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use thiserror::Error;

use crate::objects::{FieldValue, UnitFields};

/// One decoded w3q field value, mirroring the oracle's `int | float | str`.
#[derive(Debug, Clone, PartialEq)]
pub enum W3qValue {
    /// Type 0: **signed** 32-bit payload (unlike `objects::FieldValue::Int`).
    Int(i32),
    /// Type 1 (`unreal`) or 2 (`real`): IEEE-754 single precision.
    Real(f32),
    /// Any other tag: NUL-terminated bytes, decoded UTF-8 with replacement.
    Str(String),
}

impl W3qValue {
    /// Python's `str(value)` for the field types the w3q stores.
    pub fn to_py_str(&self) -> String {
        match self {
            Self::Int(value) => value.to_string(),
            Self::Real(value) => format!("{}", f64::from(*value)),
            Self::Str(value) => value.clone(),
        }
    }
}

impl Serialize for W3qValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            // The oracle's `struct.unpack_from("<f", ...)` returns an f64-widened float, and
            // `serde_json` would otherwise write the shortest *f32* decimal.
            Self::Real(value) => serializer.serialize_f64(f64::from(*value)),
            Self::Int(value) => serializer.serialize_i32(*value),
            Self::Str(value) => serializer.serialize_str(value),
        }
    }
}

/// One w3q object: base rawcode plus `(field id, level) -> value`.
#[derive(Debug, Clone, PartialEq)]
pub struct W3qEntry {
    pub original: String,
    pub fields: BTreeMap<(String, i32), W3qValue>,
}

/// `(field id, level) -> value` rendered as `"<fid>@<level>" -> value`.
struct FieldMapWire<'a>(&'a BTreeMap<(String, i32), W3qValue>);

impl Serialize for FieldMapWire<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for ((field, level), value) in self.0 {
            map.serialize_entry(&format!("{field}@{level}"), value)?;
        }
        map.end()
    }
}

#[derive(Serialize)]
struct EntryWire<'a> {
    base: &'a str,
    fields: FieldMapWire<'a>,
}

impl Serialize for W3qEntry {
    /// Serialises as `{"base": <original>, "fields": {"<fid>@<level>": value}}`, like
    /// `golden.py`'s `field_map`.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        EntryWire {
            base: &self.original,
            fields: FieldMapWire(&self.fields),
        }
        .serialize(serializer)
    }
}

/// The decoded w3q table, keyed by `c or o`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct W3qTable {
    pub entries: BTreeMap<String, W3qEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UpgradeError {
    #[error("upgrade {0:?} is not in the w3q table")]
    UnknownUpgrade(String),
    #[error("w3q read at byte {offset} needs {needed} more bytes")]
    Truncated { offset: usize, needed: usize },
    #[error("unterminated w3q string starting at byte {offset}")]
    UnterminatedString { offset: usize },
    #[error("w3q rawcode or field id at byte {offset} is not UTF-8")]
    InvalidUtf8 { offset: usize },
    #[error("field {field:?} of upgrade {upgrade} is not a number: {value:?}")]
    NotANumber {
        upgrade: String,
        field: String,
        value: String,
    },
    #[error("script rawcode is not valid hexadecimal")]
    Rawcode(#[from] crate::unpack::HexError),
    #[error("w3q is missing the MSF cascade function")]
    MissingCascades,
    #[error("w3q is missing the start-level anchor")]
    MissingStartLevels,
    #[error("script anchor at byte {offset} has no endfunction")]
    UnterminatedFunction { offset: usize },
    #[error("upgrade trigger string {0:?} is not numeric")]
    BadTriggerString(String),
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], UpgradeError> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|&end| end <= self.data.len());
        let Some(end) = end else {
            return Err(UpgradeError::Truncated {
                offset: self.pos,
                needed: len.saturating_sub(self.data.len() - self.pos),
            });
        };
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn i32(&mut self) -> Result<i32, UpgradeError> {
        let bytes = self.take(4)?;
        Ok(i32::from_le_bytes(
            bytes.try_into().expect("take(4) returned four bytes"),
        ))
    }

    fn f32(&mut self) -> Result<f32, UpgradeError> {
        let bytes = self.take(4)?;
        Ok(f32::from_le_bytes(
            bytes.try_into().expect("take(4) returned four bytes"),
        ))
    }

    /// Python's `d[p:p + 4].decode()`: strict UTF-8.
    fn text4(&mut self) -> Result<String, UpgradeError> {
        let offset = self.pos;
        let bytes = self.take(4)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| UpgradeError::InvalidUtf8 { offset })
    }

    /// The type-3 form: bytes up to the next NUL, decoded UTF-8 with replacement.
    fn string(&mut self) -> Result<String, UpgradeError> {
        let rest = &self.data[self.pos..];
        let Some(len) = rest.iter().position(|&byte| byte == 0) else {
            return Err(UpgradeError::UnterminatedString { offset: self.pos });
        };
        let text = String::from_utf8_lossy(&rest[..len]).into_owned();
        self.pos += len + 1;
        Ok(text)
    }
}

impl W3qTable {
    /// Decode `war3map.w3q` exactly as `ordr/upgrades.py::read_w3q`.
    ///
    /// The version word is skipped without checking, counts are signed, each entry has a
    /// `(level, data_ptr)` word pair before its value, and every value is followed by an ignored
    /// `end` word. Trailing bytes are not rejected (the oracle does not check EOF either).
    pub fn parse(bytes: &[u8]) -> Result<Self, UpgradeError> {
        let mut cursor = Cursor {
            data: bytes,
            pos: 4,
        };
        let mut entries = BTreeMap::new();
        for _table in 0..2 {
            let count = cursor.i32()?;
            for _ in 0..count {
                let original = cursor.text4()?;
                let offset = cursor.pos;
                let new_bytes = cursor.take(4)?.to_vec();
                let trimmed_end = new_bytes
                    .iter()
                    .rposition(|&byte| byte != 0)
                    .map_or(0, |index| index + 1);
                let custom = std::str::from_utf8(&new_bytes[..trimmed_end])
                    .map(str::to_owned)
                    .map_err(|_| UpgradeError::InvalidUtf8 { offset })?;
                let mod_count = cursor.i32()?;
                let mut fields = BTreeMap::new();
                for _ in 0..mod_count {
                    let field_id = cursor.text4()?;
                    let field_type = cursor.i32()?;
                    let level = cursor.i32()?;
                    cursor.i32()?; // data pointer, ignored by the oracle
                    let value = match field_type {
                        0 => W3qValue::Int(cursor.i32()?),
                        1 | 2 => W3qValue::Real(cursor.f32()?),
                        _ => W3qValue::Str(cursor.string()?),
                    };
                    cursor.take(4)?; // trailing `end` word, always 0 and ignored
                    fields.insert((field_id, level), value);
                }
                let key = if custom.is_empty() {
                    original.clone()
                } else {
                    custom
                };
                entries.insert(key, W3qEntry { original, fields });
            }
        }
        Ok(Self { entries })
    }
}

/// `war3map.wts` string table: `STRING n` -> body.
///
/// Reproduces `ordr/upgrades.py::wts` (regex `STRING (\d+)\r?\n(?://[^\n]*\n)?\{\r?\n(.*?)\r?\n\}`,
/// `re.S`): the optional single `//` comment line, optional CRLF, and a non-greedy body that stops
/// at the first line ending in `}`. A duplicated id keeps the later block.
pub fn parse_wts(text: &str) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    while let Some(rel) = text[pos..].find("STRING ") {
        let start = pos + rel;
        let mut i = start + "STRING ".len();
        let digits_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let Some(id) = text[digits_start..i].parse::<u32>().ok() else {
            pos = start + 1;
            continue;
        };
        // `\r?\n`
        if bytes.get(i) == Some(&b'\r') {
            i += 1;
        }
        if bytes.get(i) != Some(&b'\n') {
            pos = start + 1;
            continue;
        }
        i += 1;
        // optional `//[^\n]*\n`
        if text[i..].starts_with("//") {
            let Some(nl) = text[i..].find('\n') else {
                pos = start + 1;
                continue;
            };
            i += nl + 1;
        }
        if bytes.get(i) != Some(&b'{') {
            pos = start + 1;
            continue;
        }
        i += 1;
        if bytes.get(i) == Some(&b'\r') {
            i += 1;
        }
        if bytes.get(i) != Some(&b'\n') {
            pos = start + 1;
            continue;
        }
        i += 1;
        let body_start = i;
        let Some(nl) = text[body_start..].find("\n}") else {
            pos = start + 1;
            continue;
        };
        let nl_at = body_start + nl;
        let body_end = if nl_at > body_start && bytes[nl_at - 1] == b'\r' {
            nl_at - 1
        } else {
            nl_at
        };
        out.insert(id, text[body_start..body_end].to_owned());
        pos = nl_at + 2;
    }
    out
}

/// Python's `_s`: resolve a `TRIGSTR_<n>` field through the wts table.
fn resolve(value: W3qValue, strings: &BTreeMap<u32, String>) -> Result<W3qValue, UpgradeError> {
    let W3qValue::Str(text) = &value else {
        return Ok(value);
    };
    let Some(rest) = text.strip_prefix("TRIGSTR_") else {
        return Ok(value);
    };
    let id = rest
        .parse::<u32>()
        .map_err(|_| UpgradeError::BadTriggerString(text.clone()))?;
    Ok(strings
        .get(&id)
        .map_or(value.clone(), |text| W3qValue::Str(text.clone())))
}

/// One attack-damage (`ratx`) upgrade, keyed by the first `gefN` level that names `ratx`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ratx {
    pub base: f64,
    #[serde(rename = "mod")]
    pub increment: f64,
    pub max: i64,
    pub gold: i64,
    /// WC3 `Rugf` base gold cost (`100` when `gglb` is omitted in `war3map.w3q`).
    #[serde(skip)]
    pub inherited_gold: i64,
    pub gold_inc: i64,
    pub wood: i64,
    pub time: i64,
    /// `greq@13` resolved through the wts table; `None` when absent or empty.
    pub req13: Option<String>,
}

/// One attack-speed (`ratt`) upgrade effect from `war3map.w3q` (or inherited `Rugf` base).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ratt {
    pub base: f64,
    #[serde(rename = "mod")]
    pub increment: f64,
}

/// One `h06S` (연구소) global aura research (`MSF :20467-20475`, `war3map.w3q`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabResearch {
    pub id: &'static str,
    pub gold: i64,
    pub wood: i64,
    pub aura_ability: &'static str,
    pub is_regen: bool,
}

/// The four `h06S` global aura researches (`MSF :20467-20475`, `war3map.w3q`).
pub const LAB_RESEARCHES: [LabResearch; 4] = [
    LabResearch {
        id: "Rhra",
        gold: 15_000,
        wood: 1,
        aura_ability: "A0P8",
        is_regen: false,
    },
    LabResearch {
        id: "Rhfc",
        gold: 15_000,
        wood: 2,
        aura_ability: "A0P9",
        is_regen: false,
    },
    LabResearch {
        id: "Rhgb",
        gold: 25_000,
        wood: 2,
        aura_ability: "A0PA",
        is_regen: true,
    },
    LabResearch {
        id: "Rhpt",
        gold: 25_000,
        wood: 3,
        aura_ability: "A0PB",
        is_regen: true,
    },
];

/// Look up one of the four `h06S` Lab researches by upgrade id.
pub fn lab_research(id: &str) -> Option<&'static LabResearch> {
    LAB_RESEARCHES.iter().find(|r| r.id == id)
}

/// Current research levels, keyed by upgrade rawcode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelState(pub BTreeMap<String, i64>);

impl LevelState {
    pub fn get(&self, id: &str) -> i64 {
        self.0.get(id).copied().unwrap_or(0)
    }
}

/// Everything `ordr/upgrades.py` derives from the map bytes and the script.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UpgradeTable {
    /// The raw w3q table (110 entries).
    pub w3q: W3qTable,
    /// Attack-damage upgrades only (40 entries).
    pub ratx: BTreeMap<String, Ratx>,
    /// Attack-speed (`ratt` / inherited `Rugf`) upgrades.
    pub ratt: BTreeMap<String, Ratt>,
    /// Unit rawcode -> upgrade ids from its `upgr` field.
    pub applies: BTreeMap<String, Vec<String>>,
    /// Upgrade id -> unit rawcodes from their `ures` fields.
    pub researchers: BTreeMap<String, Vec<String>>,
    /// Research id -> child upgrade ids granted +1 level by the MSF function.
    pub cascades: BTreeMap<String, Vec<String>>,
    /// Upgrade id -> level granted at unit creation.
    pub start_levels: BTreeMap<String, i64>,
    /// The `war3map.wts` table, kept for `name` (Python's module-level `wts()`).
    pub strings: BTreeMap<u32, String>,
}

impl UpgradeTable {
    /// Build every derived table.
    ///
    /// `units` must come from `objects::read_unit_fields_python_compat` so that `applies` and
    /// `researchers` see the same 1408-key dictionary as the oracle (including the NUL key).
    pub fn load(
        w3q: &[u8],
        units: &UnitFields,
        script: &str,
        wts_text: &str,
    ) -> Result<Self, UpgradeError> {
        let strings = parse_wts(wts_text);
        let table = W3qTable::parse(w3q)?;
        let ratx = ratx_table(&table, &strings)?;
        let ratt = ratt_table(&table, &strings)?;
        Ok(Self {
            applies: applies(units),
            researchers: researchers(units),
            cascades: cascades(script)?,
            start_levels: start_levels(script)?,
            w3q: table,
            ratx,
            ratt,
            strings,
        })
    }

    pub fn get(&self, id: &str) -> Option<&W3qEntry> {
        self.w3q.entries.get(id)
    }

    pub fn len(&self) -> usize {
        self.w3q.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.w3q.entries.is_empty()
    }

    /// Cost of the next level of `id`, given the current level: `(gold + gold_inc * lv, wood)`.
    pub fn next_cost(&self, id: &str, level: i64) -> Result<(i64, i64), UpgradeError> {
        self.next_cost_for(id, level, false)
    }

    /// Cost of the next level of `id`, accounting for `Rugf` inherited `gglb=100` under `autonomous`.
    pub fn next_cost_for(
        &self,
        id: &str,
        level: i64,
        autonomous: bool,
    ) -> Result<(i64, i64), UpgradeError> {
        let ratx = self
            .ratx
            .get(id)
            .ok_or_else(|| UpgradeError::UnknownUpgrade(id.to_owned()))?;
        let base_gold = if autonomous {
            ratx.inherited_gold
        } else {
            ratx.gold
        };
        Ok((base_gold + ratx.gold_inc * level, ratx.wood))
    }

    /// `lv >= max` blocks; the 13th level also requires `r00h` when the row carries `greq@13`.
    pub fn can_research(&self, id: &str, level: i64, has_r00h: bool) -> Result<bool, UpgradeError> {
        let ratx = self
            .ratx
            .get(id)
            .ok_or_else(|| UpgradeError::UnknownUpgrade(id.to_owned()))?;
        if level >= ratx.max {
            return Ok(false);
        }
        if level + 1 >= 13 && ratx.req13.is_some() && !has_r00h {
            return Ok(false);
        }
        Ok(true)
    }

    /// Advance `id` by one level, then +1 every child in its MSF cascade.
    ///
    /// Like the oracle, this does **not** enforce `can_research`: the max level and the `r00h`
    /// gate are the caller's pre-check, exactly as in `ordr/upgrades.py::research`.
    pub fn research(&self, id: &str, state: &mut LevelState) -> Result<(), UpgradeError> {
        *state.0.entry(id.to_owned()).or_insert(0) += 1;
        for child in self.cascades.get(id).map(Vec::as_slice).unwrap_or(&[]) {
            *state.0.entry(child.clone()).or_insert(0) += 1;
        }
        Ok(())
    }

    /// Sum `base + mod * (L - 1)` over the upgrades that apply to `unit` and have `L > 0`.
    ///
    /// Additions run in `upgr`-field order, like the oracle's `tot += ...`.
    pub fn bonus(&self, unit: &str, state: &LevelState) -> f64 {
        let mut total = 0.0f64;
        for id in self.applies.get(unit).map(Vec::as_slice).unwrap_or(&[]) {
            let level = state.get(id);
            if level > 0 {
                if let Some(ratx) = self.ratx.get(id) {
                    total += ratx.base + ratx.increment * (level - 1) as f64;
                }
            }
        }
        total
    }

    /// Sum `ratt` (or inherited `Rugf` `base + mod * (L - 1)`) attack-speed bonus for `unit`.
    pub fn attack_speed_bonus(&self, unit: &str, state: &LevelState) -> f64 {
        let mut total = 0.0f64;
        for id in self.applies.get(unit).map(Vec::as_slice).unwrap_or(&[]) {
            let level = state.get(id);
            if level > 0 {
                if let Some(ratt) = self.ratt.get(id) {
                    total += ratt.base + ratt.increment * (level - 1) as f64;
                }
            }
        }
        total
    }

    /// The `gnam@1` name of `id`, resolved through the wts table; `None` for an unknown id.
    pub fn name(&self, id: &str) -> Option<String> {
        let entry = self.w3q.entries.get(id)?;
        let value = entry.fields.get(&("gnam".to_owned(), 1));
        let Some(value) = value else {
            return Some(String::new());
        };
        resolve(value.clone(), &self.strings)
            .ok()
            .map(|resolved| resolved.to_py_str())
    }
}

/// `ordr/upgrades.py::upgrades`: the `ratx` rows.
pub fn ratx_table(
    table: &W3qTable,
    strings: &BTreeMap<u32, String>,
) -> Result<BTreeMap<String, Ratx>, UpgradeError> {
    let mut out = BTreeMap::new();
    for (uid, entry) in &table.entries {
        let mut effect = None;
        for index in 1..=4 {
            let field = format!("gef{index}");
            let value = resolved_field(entry, &field, W3qValue::Str(String::new()), strings)?;
            if value.to_py_str() == "ratx" {
                effect = Some(index);
                break;
            }
        }
        let Some(index) = effect else {
            continue;
        };
        let number = |field: String, default: W3qValue| -> Result<f64, UpgradeError> {
            resolved_field(entry, &field, default, strings)?.to_f64(uid, &field)
        };
        let integer = |field: String, default: W3qValue| -> Result<i64, UpgradeError> {
            resolved_field(entry, &field, default, strings)?.to_i64(uid, &field)
        };
        // `_s(f.get(("greq", 13))) or None`: absent, unresolvable-free, and empty all mean None.
        let req13 = match entry.fields.get(&("greq".to_owned(), 13)) {
            None => None,
            Some(value) => {
                let text = resolve(value.clone(), strings)?.to_py_str();
                if text.is_empty() {
                    None
                } else {
                    Some(text)
                }
            }
        };
        let explicit_gold = entry.fields.contains_key(&("gglb".to_owned(), 0));
        let gold = integer("gglb".to_owned(), W3qValue::Int(0))?;
        let inherited_gold = if !explicit_gold && entry.original == "Rugf" {
            100
        } else {
            gold
        };
        out.insert(
            uid.clone(),
            Ratx {
                base: number(format!("gba{index}"), W3qValue::Int(0))?,
                increment: number(format!("gmo{index}"), W3qValue::Int(0))?,
                max: integer("glvl".to_owned(), W3qValue::Int(1))?,
                gold,
                inherited_gold,
                gold_inc: integer("gglm".to_owned(), W3qValue::Int(0))?,
                wood: integer("glmb".to_owned(), W3qValue::Int(0))?,
                time: integer("gtib".to_owned(), W3qValue::Int(0))?,
                req13,
            },
        );
    }
    Ok(out)
}

/// Extract `ratt` (and inherited `Rugf` base) attack-speed rows from `war3map.w3q`.
pub fn ratt_table(
    table: &W3qTable,
    strings: &BTreeMap<u32, String>,
) -> Result<BTreeMap<String, Ratt>, UpgradeError> {
    let mut out = BTreeMap::new();
    for (uid, entry) in &table.entries {
        let mut explicit_effect = None;
        for index in 1..=4 {
            let field = format!("gef{index}");
            if entry.fields.contains_key(&(field.clone(), 0))
                && resolved_field(entry, &field, W3qValue::Str(String::new()), strings)?
                    .to_py_str()
                    == "ratt"
            {
                explicit_effect = Some(index);
                break;
            }
        }
        let (base, increment) = if let Some(index) = explicit_effect {
            let b = resolved_field(
                entry,
                &format!("gba{index}"),
                W3qValue::Real(0.0),
                strings,
            )?
            .to_f64(uid, &format!("gba{index}"))?;
            let m = resolved_field(
                entry,
                &format!("gmo{index}"),
                W3qValue::Real(0.0),
                strings,
            )?
            .to_f64(uid, &format!("gmo{index}"))?;
            (b, m)
        } else if entry.original == "Rugf" && !entry.fields.contains_key(&("gef1".to_owned(), 0)) {
            let b = resolved_field(entry, "gba1", W3qValue::Real(0.25), strings)?
                .to_f64(uid, "gba1")?;
            let m = resolved_field(entry, "gmo1", W3qValue::Real(0.0), strings)?
                .to_f64(uid, "gmo1")?;
            (b, m)
        } else {
            continue;
        };
        if base != 0.0 || increment != 0.0 {
            out.insert(
                uid.clone(),
                Ratt {
                    base,
                    increment,
                },
            );
        }
    }
    Ok(out)
}

impl W3qValue {
    fn to_f64(&self, upgrade: &str, field: &str) -> Result<f64, UpgradeError> {
        match self {
            Self::Int(value) => Ok(f64::from(*value)),
            Self::Real(value) => Ok(f64::from(*value)),
            Self::Str(value) => value
                .trim()
                .parse::<f64>()
                .map_err(|_| UpgradeError::NotANumber {
                    upgrade: upgrade.to_owned(),
                    field: field.to_owned(),
                    value: value.clone(),
                }),
        }
    }

    fn to_i64(&self, upgrade: &str, field: &str) -> Result<i64, UpgradeError> {
        match self {
            Self::Int(value) => Ok(i64::from(*value)),
            Self::Real(value) => Ok(f64::from(*value).trunc() as i64),
            Self::Str(value) => value
                .trim()
                .parse::<i64>()
                .map_err(|_| UpgradeError::NotANumber {
                    upgrade: upgrade.to_owned(),
                    field: field.to_owned(),
                    value: value.clone(),
                }),
        }
    }
}

/// `f.get((field, 0), default)`, with the default resolved as well and `_s` applied.
fn resolved_field(
    entry: &W3qEntry,
    field: &str,
    default: W3qValue,
    strings: &BTreeMap<u32, String>,
) -> Result<W3qValue, UpgradeError> {
    let key = (field.to_owned(), 0);
    match entry.fields.get(&key) {
        Some(value) => resolve(value.clone(), strings),
        None => resolve(default, strings),
    }
}

/// Python's `str(field)` for a unit field, then `split(',')` dropping empty tokens.
fn split_field(fields: &BTreeMap<String, FieldValue>, field: &str) -> Vec<String> {
    let text = match fields.get(field) {
        None => String::new(),
        Some(FieldValue::Str(value)) => value.clone(),
        Some(FieldValue::Int(value)) => value.to_string(),
        Some(FieldValue::Float(value)) => format!("{}", f64::from(*value)),
    };
    text.split(',')
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `ordr/upgrades.py::applies`: unit -> upgrade ids in its `upgr` field.
pub fn applies(units: &UnitFields) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for (unit, fields) in units {
        for upgrade in split_field(fields, "upgr") {
            out.entry(unit.clone())
                .or_insert_with(Vec::new)
                .push(upgrade);
        }
    }
    out
}

/// `ordr/upgrades.py::researchers`: upgrade id -> units that list it in `ures`.
pub fn researchers(units: &UnitFields) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for (unit, fields) in units {
        for upgrade in split_field(fields, "ures") {
            out.entry(upgrade)
                .or_insert_with(Vec::new)
                .push(unit.clone());
        }
    }
    out
}

/// `ordr/upgrades.py::cascades`: the MSF function's research children.
///
/// Anchors on `t.index("function MSF takes")` and `t.index("endfunction", s)`; a missing anchor is
/// an error, like Python's `ValueError`.
pub fn cascades(script: &str) -> Result<BTreeMap<String, Vec<String>>, UpgradeError> {
    let start = script
        .find("function MSF takes")
        .ok_or(UpgradeError::MissingCascades)?;
    let end = script[start..]
        .find("endfunction")
        .map(|offset| start + offset)
        .ok_or(UpgradeError::UnterminatedFunction { offset: start })?;
    let body = &script[start..end];
    let mut out = BTreeMap::new();
    let mut pos = 0usize;
    while let Some(rel) = body[pos..].find("if GetResearched()==$") {
        let at = pos + rel;
        let bytes = body.as_bytes();
        let mut i = at + "if GetResearched()==$".len();
        let key_start = i;
        if !take_word8(bytes, &mut i) || !body[i..].starts_with(" then\n") {
            pos = at + 1;
            continue;
        }
        let key = &body[key_start..i];
        i += " then\n".len();
        // `((?:call SetPlayerTechResearched.*\n)+)`: one or more full lines.
        let children_start = i;
        while body[i..].starts_with("call SetPlayerTechResearched") {
            let Some(nl) = body[i..].find('\n') else {
                break;
            };
            i += nl + 1;
        }
        if i == children_start {
            pos = at + 1;
            continue;
        }
        let children = &body[children_start..i];
        out.insert(
            crate::unpack::h(key)?,
            find_tech_writes(children, "SetPlayerTechResearched(ZSF,$"),
        );
        pos = i;
    }
    Ok(out)
}

/// `ordr/upgrades.py::start_levels`: upgrades granted when the map creates the player unit.
pub fn start_levels(script: &str) -> Result<BTreeMap<String, i64>, UpgradeError> {
    let start = script
        .find("set TC[r9o]=CreateUnit(Player(r9o),$68303651")
        .ok_or(UpgradeError::MissingStartLevels)?;
    let end = script[start..]
        .find("endfunction")
        .map(|offset| start + offset)
        .ok_or(UpgradeError::UnterminatedFunction { offset: start })?;
    let mut out = BTreeMap::new();
    for raw in find_tech_writes(&script[start..end], "SetPlayerTechResearched(g9o,$") {
        out.insert(raw, 1);
    }
    Ok(out)
}

/// Find every `<needle><8 hex chars>` and decode the rawcode.
fn find_tech_writes(text: &str, needle: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = text[pos..].find(needle) {
        let at = pos + rel;
        let mut i = at + needle.len();
        let start = i;
        if !take_word8(bytes, &mut i) {
            pos = at + 1;
            continue;
        }
        let Ok(raw) = crate::unpack::h(&text[start..i]) else {
            pos = at + 1;
            continue;
        };
        out.push(raw);
        pos = i;
    }
    out
}

fn take_word8(bytes: &[u8], index: &mut usize) -> bool {
    let end = *index + 8;
    if end > bytes.len()
        || !bytes[*index..end]
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return false;
    }
    *index = end;
    true
}

impl fmt::Display for W3qTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "w3q[{}]", self.entries.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(value: i32) -> Vec<u8> {
        value.to_le_bytes().to_vec()
    }

    /// One modification: field id, type, level, value bytes, and the ignored words.
    type ModSpec<'a> = (&'a str, i32, i32, Vec<u8>);

    /// One entry: original id, custom id, modifications.
    type EntrySpec<'a> = (&'a str, &'a str, Vec<ModSpec<'a>>);

    fn build(entries: &[EntrySpec<'_>]) -> Vec<u8> {
        let mut bytes = word(2);
        bytes.extend(word(entries.len() as i32));
        for (original, custom, mods) in entries {
            bytes.extend_from_slice(original.as_bytes());
            let mut new_id = [0u8; 4];
            let custom_bytes = custom.as_bytes();
            new_id[..custom_bytes.len()].copy_from_slice(custom_bytes);
            bytes.extend_from_slice(&new_id);
            bytes.extend(word(mods.len() as i32));
            for (field, field_type, level, payload) in mods {
                bytes.extend_from_slice(field.as_bytes());
                bytes.extend(word(*field_type));
                bytes.extend(word(*level));
                bytes.extend(word(0));
                bytes.extend_from_slice(payload);
                bytes.extend(word(0));
            }
        }
        bytes.extend(word(0)); // empty table 1
        bytes
    }

    fn int_payload(value: i32) -> Vec<u8> {
        word(value)
    }

    fn str_payload(value: &str) -> Vec<u8> {
        let mut bytes = value.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }

    #[test]
    fn reads_leveled_fields_signed_and_keyed_by_custom_or_original() {
        let bytes = build(&[
            (
                "Rugf",
                "\0\0\0",
                vec![
                    ("gglb", 0, 0, int_payload(-7)),
                    ("gba1", 1, 0, 0.1f32.to_le_bytes().to_vec()),
                    ("gcls", 3, 0, str_payload("TRIGSTR_5")),
                ],
            ),
            ("Rabc", "R001", vec![("glvl", 0, 0, int_payload(3))]),
        ]);
        let table = W3qTable::parse(&bytes).expect("valid w3q");
        assert_eq!(table.entries.len(), 2);
        assert_eq!(table.entries["Rugf"].original, "Rugf");
        assert_eq!(
            table.entries["Rugf"].fields[&("gglb".to_owned(), 0)],
            W3qValue::Int(-7)
        );
        assert_eq!(
            table.entries["Rugf"].fields[&("gcls".to_owned(), 0)],
            W3qValue::Str("TRIGSTR_5".to_owned())
        );
        let level_key = ("gba1".to_owned(), 0);
        let W3qValue::Real(value) = table.entries["Rugf"].fields[&level_key] else {
            panic!("gba1 must be a real");
        };
        assert_eq!(f64::from(value), 0.10000000149011612);
    }

    #[test]
    fn wts_resolves_trigger_strings() {
        let text =
            "\u{feff}STRING 5\r\n// note\r\n{\r\nRugf\r\n}\r\nSTRING 6\r\n{\r\na\r\nb\r\n}\r\n";
        let strings = parse_wts(text);
        assert_eq!(strings[&5], "Rugf");
        assert_eq!(strings[&6], "a\r\nb");
        assert_eq!(strings.len(), 2);
    }

    #[test]
    fn cascades_and_start_levels_read_the_script() {
        let script = "\
function MSF takes nothing returns nothing
if GetResearched()==$52303030 then
call SetPlayerTechResearched(ZSF,$52303158,1)
call SetPlayerTechResearched(ZSF,$5230314a,1)
endif
if GetResearched()==$52303032 then
call SetPlayerTechResearched(ZSF,$52303233,1)
endif
endfunction
function X takes nothing returns nothing
set TC[r9o]=CreateUnit(Player(r9o),$68303651,0,0,0)
call SetPlayerTechResearched(g9o,$52303030,1)
call SetPlayerTechResearched(g9o,$52303031,1)
endfunction
";
        let map = cascades(script).expect("MSF anchor");
        assert_eq!(map["R000"], vec!["R01X", "R01J"]);
        assert_eq!(map["R002"], vec!["R023"]);
        assert_eq!(start_levels(script).expect("anchor").len(), 2);
        assert_eq!(
            cascades("no anchor").unwrap_err(),
            UpgradeError::MissingCascades
        );
    }

    #[test]
    fn next_cost_and_the_thirteenth_level_gate() {
        let mut table = UpgradeTable::default();
        table.ratx.insert(
            "R000".to_owned(),
            Ratx {
                base: 7250.0,
                increment: 725.0,
                max: 21,
                gold: 70,
                inherited_gold: 70,
                gold_inc: 50,
                wood: 3,
                time: 0,
                req13: Some("R00H".to_owned()),
            },
        );
        assert_eq!(table.next_cost("R000", 2).unwrap(), (170, 3));
        // The 13th level needs r00h: `lv + 1 >= 13 && req13 && !has_r00h`.
        assert!(table.can_research("R000", 11, false).unwrap());
        assert!(!table.can_research("R000", 12, false).unwrap());
        assert!(table.can_research("R000", 12, true).unwrap());
        assert!(table.can_research("R000", 13, true).unwrap());
        // `lv >= max` is the only other block.
        assert!(!table.can_research("R000", 21, true).unwrap());
        assert!(table.next_cost("R999", 0).is_err());
    }

    #[test]
    fn research_applies_cascades_and_bonus_sums_in_order() {
        let mut table = UpgradeTable::default();
        for (id, base, increment) in [("R000", 7250.0, 725.0), ("R001", 725.0, 725.0)] {
            table.ratx.insert(
                id.to_owned(),
                Ratx {
                    base,
                    increment,
                    max: 21,
                    gold: 0,
                    inherited_gold: 0,
                    gold_inc: 50,
                    wood: 0,
                    time: 0,
                    req13: None,
                },
            );
        }
        table.applies.insert(
            "H000".to_owned(),
            vec!["R000".to_owned(), "R001".to_owned()],
        );
        table
            .cascades
            .insert("R000".to_owned(), vec!["R001".to_owned()]);
        let mut state = LevelState::default();
        table.bonus("H000", &state);
        table.research("R000", &mut state).unwrap();
        assert_eq!(state.get("R000"), 1);
        assert_eq!(state.get("R001"), 1);
        assert_eq!(table.bonus("H000", &state), 7250.0 + 725.0);
        table.research("R000", &mut state).unwrap();
        assert_eq!(table.bonus("H000", &state), 7250.0 + 725.0 + 725.0 + 725.0);
        assert_eq!(table.bonus("H999", &state), 0.0);
    }
}
