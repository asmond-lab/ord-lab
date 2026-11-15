//! Parsers for the Warcraft III object-data files.
//!
//! `war3map.w3u` (units), `war3map.w3a` (abilities), `war3map.w3t` (items), `war3map.w3q`
//! (upgrades) and `war3map.w3d` (doodads) share one container: a version word, an original-object
//! table, a custom-object table, and then per-object field modifications. Only the field type
//! tables differ. The binary reader lives in [`ObjectTable::parse`]; the typed entry points below
//! just name the kind.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Which object-data file is being read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectKind {
    Unit,
    Ability,
    Item,
    Upgrade,
    Doodad,
}

impl ObjectKind {
    /// File extension used by the map archive.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Unit => "w3u",
            Self::Ability => "w3a",
            Self::Item => "w3t",
            Self::Upgrade => "w3q",
            Self::Doodad => "w3d",
        }
    }
}

/// One decoded object field. The raw type code is kept for values the port does not decode yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ObjectValue {
    Int(i32),
    Real(f32),
    Unreal(f32),
    String(String),
    Bool(bool),
    Char(char),
    Unresolved { code: u32, payload: Vec<u8> },
}

/// One original or custom object and its overrides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectEntry {
    /// Rawcode the entry derives from.
    pub original: String,
    /// Rawcode of the entry itself.
    pub new_id: String,
    /// `true` for entries in the custom-object table.
    pub modified: bool,
    pub fields: BTreeMap<String, ObjectValue>,
}

/// A decoded object-data table.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ObjectTable {
    pub entries: Vec<ObjectEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ObjectError {
    #[error("{kind:?} object file is truncated at byte {offset}: need {needed} more bytes")]
    Truncated {
        kind: ObjectKind,
        offset: usize,
        needed: usize,
    },
    #[error("unknown field type code {code:#x} in a {kind:?} object file")]
    UnknownFieldType { kind: ObjectKind, code: u32 },
    #[error("{kind:?} object file declares {declared} entries but {parsed} were parsed")]
    CountMismatch {
        kind: ObjectKind,
        declared: usize,
        parsed: usize,
    },
    #[error("object file has an unsupported version {version}")]
    UnsupportedVersion { version: u32 },
    #[error("{kind:?} object file parse stopped at byte {pos}, file is {len} bytes")]
    TrailingBytes {
        kind: ObjectKind,
        pos: usize,
        len: usize,
    },
}

/// action_inventory.parse_objects: w3u/w3t are unlevelled; w3a/w3d/w3q carry a level word.
fn is_leveled(kind: ObjectKind) -> bool {
    matches!(
        kind,
        ObjectKind::Ability | ObjectKind::Doodad | ObjectKind::Upgrade
    )
}

/// Python's "new if table == 1 and new.strip('\\x00') else orig".
fn entry_key(entry: &ObjectEntry) -> &str {
    if entry.modified && !entry.new_id.trim_matches('\0').is_empty() {
        &entry.new_id
    } else {
        &entry.original
    }
}

impl ObjectTable {
    /// Decode one object-data file exactly as ordr/action_inventory.py::parse_objects.
    pub fn parse(kind: ObjectKind, bytes: &[u8]) -> Result<Self, ObjectError> {
        let len = bytes.len();
        let mut pos = 4usize;
        let mut entries = Vec::new();
        let leveled = is_leveled(kind);

        let take = |pos: &mut usize, need: usize| -> Result<&[u8], ObjectError> {
            let end = pos.checked_add(need).filter(|&end| end <= len);
            let Some(end) = end else {
                return Err(ObjectError::Truncated {
                    kind,
                    offset: *pos,
                    needed: need - (len - *pos),
                });
            };
            let slice = &bytes[*pos..end];
            *pos = end;
            Ok(slice)
        };
        let u32_at = |pos: &mut usize| -> Result<u32, ObjectError> {
            let raw = take(pos, 4)?;
            Ok(u32::from_le_bytes(raw.try_into().expect("four bytes")))
        };
        let i32_at = |pos: &mut usize| -> Result<i32, ObjectError> {
            let raw = take(pos, 4)?;
            Ok(i32::from_le_bytes(raw.try_into().expect("four bytes")))
        };
        let f32_at = |pos: &mut usize| -> Result<f32, ObjectError> {
            let raw = take(pos, 4)?;
            Ok(f32::from_le_bytes(raw.try_into().expect("four bytes")))
        };
        let latin1 = |raw: &[u8]| -> String { raw.iter().map(|&byte| char::from(byte)).collect() };

        for table in 0..2 {
            let count = u32_at(&mut pos)? as usize;
            for _ in 0..count {
                let original = latin1(take(&mut pos, 4)?);
                let new_id = latin1(take(&mut pos, 4)?);
                let mods = u32_at(&mut pos)? as usize;
                let mut fields = BTreeMap::new();
                for _ in 0..mods {
                    let field_id = latin1(take(&mut pos, 4)?);
                    let field_type = u32_at(&mut pos)?;
                    let level = if leveled {
                        let level = i32_at(&mut pos)? as u32;
                        let _data_points = i32_at(&mut pos)?;
                        level
                    } else {
                        0
                    };
                    let value = match field_type {
                        0 => ObjectValue::Int(i32_at(&mut pos)?),
                        1 => ObjectValue::Unreal(f32_at(&mut pos)?),
                        2 => ObjectValue::Real(f32_at(&mut pos)?),
                        3 => {
                            let rest = &bytes[pos..];
                            let end = rest
                                .iter()
                                .position(|&byte| byte == 0)
                                .map(|offset| pos + offset)
                                .ok_or(ObjectError::Truncated {
                                    kind,
                                    offset: pos,
                                    needed: 1,
                                })?;
                            let text = String::from_utf8_lossy(&bytes[pos..end]).into_owned();
                            pos = end + 1;
                            ObjectValue::String(text)
                        }
                        code => return Err(ObjectError::UnknownFieldType { kind, code }),
                    };
                    take(&mut pos, 4)?; // trailing int32 "end", ignored by the oracle
                    let key = if level == 0 {
                        field_id
                    } else {
                        format!("{field_id}@{level}")
                    };
                    fields.insert(key, value);
                }
                entries.push(ObjectEntry {
                    original,
                    new_id,
                    modified: table == 1,
                    fields,
                });
            }
        }
        if pos != len {
            return Err(ObjectError::TrailingBytes { kind, pos, len });
        }
        Ok(Self { entries })
    }

    /// Lookup by the oracle's keying: a custom entry keyed by its new id, an in-place entry by
    /// its original rawcode.
    pub fn get(&self, new_id: &str) -> Option<&ObjectEntry> {
        self.entries.iter().find(|entry| entry_key(entry) == new_id)
    }

    /// An integer field (type 0, signed like struct.unpack_from("<i")).
    pub fn int_field(&self, new_id: &str, field: &str) -> Option<i32> {
        match self.get(new_id)?.fields.get(field)? {
            ObjectValue::Int(value) => Some(*value),
            _ => None,
        }
    }

    /// A real field: type 1 (unreal) or type 2 (real), both widened f32.
    pub fn real_field(&self, new_id: &str, field: &str) -> Option<f32> {
        match self.get(new_id)?.fields.get(field)? {
            ObjectValue::Real(value) | ObjectValue::Unreal(value) => Some(*value),
            _ => None,
        }
    }

    /// A string field (type 3).
    pub fn string_field(&self, new_id: &str, field: &str) -> Option<&str> {
        match self.get(new_id)?.fields.get(field)? {
            ObjectValue::String(value) => Some(value.as_str()),
            _ => None,
        }
    }
}

pub fn parse_w3u(bytes: &[u8]) -> Result<ObjectTable, ObjectError> {
    ObjectTable::parse(ObjectKind::Unit, bytes)
}

pub fn parse_w3a(bytes: &[u8]) -> Result<ObjectTable, ObjectError> {
    ObjectTable::parse(ObjectKind::Ability, bytes)
}

pub fn parse_w3t(bytes: &[u8]) -> Result<ObjectTable, ObjectError> {
    ObjectTable::parse(ObjectKind::Item, bytes)
}

pub fn parse_w3q(bytes: &[u8]) -> Result<ObjectTable, ObjectError> {
    ObjectTable::parse(ObjectKind::Upgrade, bytes)
}

pub fn parse_w3d(bytes: &[u8]) -> Result<ObjectTable, ObjectError> {
    ObjectTable::parse(ObjectKind::Doodad, bytes)
}

// ---------------------------------------------------------------------------
// `war3map.w3u` unit field table (`ordr/objects.py::read_unit_fields`)
// ---------------------------------------------------------------------------

// The Python oracle's dedicated unit reader differs from the shared container above in four
// ways, and all four are load-bearing for the golden fixture: it keys by `new_id` only, reads
// type 0 unsigned, decodes type 3 as latin-1, and does not carry a level word.

/// One decoded w3u field value, mirroring the oracle's `int | float | str`.
///
/// [`FieldValue::Int`] is `u32` because `ordr/objects.py` reads type-0 payloads with
/// `struct.unpack_from("<I", ...)`: the map's 22 negative `udup` fields decode as
/// `4294967286`-style large values, not as `-10`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FieldValue {
    /// Type 0: unsigned 32-bit payload.
    Int(u32),
    /// Type 1 (`unreal`) or 2 (`real`): IEEE-754 single precision.
    #[serde(serialize_with = "serialize_f32_as_f64")]
    Float(f32),
    /// Type 3: NUL-terminated bytes, terminator excluded, decoded as latin-1.
    Str(String),
}

/// Python's `struct.unpack_from("<f", ...)` returns a `float` whose exact value is the f32
/// widened to f64. `serde_json` writes an `f32` as the shortest decimal that round-trips as
/// *f32* (`0.1`), which `rust/oracle/diff.py` would compare against `0.10000000149011612` and
/// reject. Emitting the widened f64 reproduces the oracle bit-for-bit.
fn serialize_f32_as_f64<S>(value: &f32, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    serializer.serialize_f64(f64::from(*value))
}

/// One entry of a `war3map.w3u`, in file order (table 0 then table 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitEntry {
    /// Base rawcode the entry derives from.
    pub original: String,
    /// Custom rawcode, or four NULs meaning "modify the original in place".
    pub new_id: String,
    /// Field id -> value. Sorted by field id for deterministic output; a repeated field id keeps
    /// the later value, like Python's `fields[field_id] = value`.
    pub fields: BTreeMap<String, FieldValue>,
}

/// Unit rawcode -> field id -> value, sorted by rawcode. Python's insertion order is not part of
/// the JSON shape; a consumer that needs it should walk [`read_unit_entries`].
pub type UnitFields = BTreeMap<String, BTreeMap<String, FieldValue>>;

/// Malformed `war3map.w3u` input. Mirrors the `ValueError`s raised by `ordr/objects.py`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UnitFieldsError {
    #[error("w3u read at byte {offset} needs {needed} more bytes")]
    Truncated { offset: usize, needed: usize },
    #[error("unterminated w3u string starting at byte {offset}")]
    UnterminatedString { offset: usize },
    #[error("unknown w3u field type {code} at byte {offset}")]
    UnknownFieldType { offset: usize, code: u32 },
    #[error("w3u parse stopped at byte {pos}, file is {len} bytes")]
    TrailingBytes { pos: usize, len: usize },
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], UnitFieldsError> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|&end| end <= self.data.len());
        let Some(end) = end else {
            return Err(UnitFieldsError::Truncated {
                offset: self.pos,
                needed: len - (self.data.len() - self.pos),
            });
        };
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, UnitFieldsError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes(
            bytes.try_into().expect("take(4) returned four bytes"),
        ))
    }

    fn f32(&mut self) -> Result<f32, UnitFieldsError> {
        let bytes = self.take(4)?;
        Ok(f32::from_le_bytes(
            bytes.try_into().expect("take(4) returned four bytes"),
        ))
    }

    fn rawcode(&mut self) -> Result<String, UnitFieldsError> {
        let bytes = self.take(4)?;
        Ok(latin1(bytes))
    }

    fn string(&mut self) -> Result<String, UnitFieldsError> {
        let rest = &self.data[self.pos..];
        let Some(len) = rest.iter().position(|&byte| byte == 0) else {
            return Err(UnitFieldsError::UnterminatedString { offset: self.pos });
        };
        let text = latin1(&rest[..len]);
        self.pos += len + 1;
        Ok(text)
    }
}

/// Python's `bytes.decode("latin1")`: every byte maps to the code point of the same value.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

/// Decode both tables of a `war3map.w3u` exactly as `ordr/objects.py` does, keeping every entry in
/// file order (table 0, then table 1).
pub fn read_unit_entries(data: &[u8]) -> Result<Vec<UnitEntry>, UnitFieldsError> {
    let mut cursor = Cursor { data, pos: 4 };
    let mut entries = Vec::new();
    for _table in 0..2 {
        let count = cursor.u32()?;
        for _ in 0..count {
            let original = cursor.rawcode()?;
            let new_id = cursor.rawcode()?;
            let mod_count = cursor.u32()?;
            let mut fields = BTreeMap::new();
            for _ in 0..mod_count {
                let field_id = cursor.rawcode()?;
                let type_offset = cursor.pos;
                let field_type = cursor.u32()?;
                let value = match field_type {
                    0 => FieldValue::Int(cursor.u32()?),
                    1 | 2 => FieldValue::Float(cursor.f32()?),
                    3 => FieldValue::Str(cursor.string()?),
                    code => {
                        return Err(UnitFieldsError::UnknownFieldType {
                            offset: type_offset,
                            code,
                        });
                    }
                };
                cursor.take(4)?; // trailing int32 "end", always 0 and ignored by every reader
                fields.insert(field_id, value);
            }
            entries.push(UnitEntry {
                original,
                new_id,
                fields,
            });
        }
    }
    if cursor.pos != data.len() {
        return Err(UnitFieldsError::TrailingBytes {
            pos: cursor.pos,
            len: data.len(),
        });
    }
    Ok(entries)
}

/// Four NUL bytes as a rawcode: the "modify the original in place" marker.
const IN_PLACE: [u8; 4] = [0, 0, 0, 0];

/// Reads both tables of a `war3map.w3u` and keys each entry by
/// `new_id if new_id != "\0\0\0\0" else original`.
///
/// This is the *correct* keying: a four-NUL `new_id` means the entry modifies the original in
/// place, so it belongs under the original rawcode (`hpea` in this map). A later entry for the
/// same key replaces the earlier one outright, exactly like Python's `units[new_id] = fields`.
///
/// Python's `read_unit_fields` keys by `new_id` unconditionally and therefore loses that entry
/// under a literal NUL key; [`read_unit_fields_python_compat`] reproduces that behaviour.
pub fn read_unit_fields(data: &[u8]) -> Result<UnitFields, UnitFieldsError> {
    Ok(read_unit_entries(data)?
        .into_iter()
        .map(|entry| {
            let key = if entry.new_id.as_bytes() == IN_PLACE {
                entry.original
            } else {
                entry.new_id
            };
            (key, entry.fields)
        })
        .collect())
}

/// Byte-for-byte reproduction of `ordr/objects.py::read_unit_fields`: both tables are read, every
/// entry is keyed by `new_id` alone, and a repeated key keeps the later table's fields.
///
/// Because this mirrors the oracle's defect, the map's single in-place entry (`hpea`) lands under
/// the literal key `"\0\0\0\0"` and `hpea` is absent. This is the shape recorded in
/// `rust/oracle/golden.json`, so it is what the diff harness compares.
pub fn read_unit_fields_python_compat(data: &[u8]) -> Result<UnitFields, UnitFieldsError> {
    Ok(read_unit_entries(data)?
        .into_iter()
        .map(|entry| (entry.new_id, entry.fields))
        .collect())
}

#[cfg(test)]
mod w3u_tests {
    use super::*;

    fn u32_bytes(value: u32) -> Vec<u8> {
        value.to_le_bytes().to_vec()
    }

    struct Builder(Vec<u8>);

    /// One field modification: field id, type code, raw value bytes.
    type ModSpec<'a> = (&'a [u8; 4], u32, Vec<u8>);

    /// One entry: original rawcode, new rawcode, field modifications.
    type EntrySpec<'a> = (&'a [u8; 4], &'a [u8; 4], Vec<ModSpec<'a>>);

    impl Builder {
        fn new() -> Self {
            let mut bytes = u32_bytes(2); // version 2, never checked
            bytes.extend(u32_bytes(0));
            Self(bytes)
        }

        fn table(&mut self, entries: &[EntrySpec<'_>]) {
            // Rewrite the last table's count in place: the builder appends one table at a time.
            let count_at = self.0.len() - 4;
            self.0[count_at..].copy_from_slice(&u32_bytes(entries.len() as u32));
            for (original, new_id, mods) in entries {
                self.0.extend_from_slice(*original);
                self.0.extend_from_slice(*new_id);
                self.0.extend(u32_bytes(mods.len() as u32));
                for (field_id, field_type, payload) in mods {
                    self.0.extend_from_slice(*field_id);
                    self.0.extend(u32_bytes(*field_type));
                    self.0.extend_from_slice(payload);
                    self.0.extend(u32_bytes(0));
                }
            }
            self.0.extend(u32_bytes(0)); // placeholder count for the next table
        }

        fn finish(mut self) -> Vec<u8> {
            self.0.truncate(self.0.len() - 4);
            self.0
        }
    }

    fn two_table_w3u() -> Vec<u8> {
        let mut builder = Builder::new();
        builder.table(&[(
            b"hpea",
            b"\0\0\0\0",
            vec![
                (b"uhpm", 0, u32_bytes(220)),
                (b"ua1c", 2, 0.1f32.to_le_bytes().to_vec()),
            ],
        )]);
        builder.table(&[
            (
                b"hfoo",
                b"h001",
                vec![(b"umdl", 3, b"units\\footman.mdl\0".to_vec())],
            ),
            // Same new id twice: Python replaces the first entry's fields wholesale.
            (b"h002", b"H000", vec![(b"ugol", 0, u32_bytes(5))]),
            (b"h003", b"H000", vec![(b"ugol", 0, u32_bytes(7))]),
        ]);
        builder.finish()
    }

    #[test]
    fn reads_both_tables_and_keys_the_in_place_entry_by_original() {
        let bytes = two_table_w3u();
        let correct = read_unit_fields(&bytes).expect("valid w3u");
        assert_eq!(correct.len(), 3);
        assert!(correct.contains_key("hpea"));
        assert!(!correct.contains_key("\0\0\0\0"));
        assert_eq!(correct["hpea"]["uhpm"], FieldValue::Int(220));
    }

    #[test]
    fn python_compat_keeps_the_nul_key_and_last_entry_wins() {
        let bytes = two_table_w3u();
        let compat = read_unit_fields_python_compat(&bytes).expect("valid w3u");
        assert_eq!(compat.len(), 3);
        assert!(compat.contains_key("\0\0\0\0"));
        assert!(!compat.contains_key("hpea"));
        assert_eq!(compat["H000"]["ugol"], FieldValue::Int(7));
    }

    #[test]
    fn floats_serialise_as_the_widened_f64_the_oracle_holds() {
        let compat = read_unit_fields_python_compat(&two_table_w3u()).expect("valid w3u");
        let json = serde_json::to_string(&compat["\0\0\0\0"]).expect("serialisable");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed["ua1c"].as_f64(), Some(f64::from(0.1f32)));
        assert_eq!(parsed["ua1c"].as_f64(), Some(0.10000000149011612));
    }

    #[test]
    fn strings_decode_as_latin1() {
        let mut builder = Builder::new();
        let mut payload = vec![0xec, 0x97, 0x86, 0x2e, 0x6d, 0x64, 0x6c];
        payload.push(0);
        builder.table(&[(b"hpea", b"h001", vec![(b"umdl", 3, payload)])]);
        builder.table(&[]);
        let fields = read_unit_fields_python_compat(&builder.finish()).expect("valid w3u");
        assert_eq!(
            fields["h001"]["umdl"],
            FieldValue::Str("\u{ec}\u{97}\u{86}.mdl".to_owned()),
            "the oracle keeps these bytes as latin-1 mojibake, not as UTF-8 `없음.mdl`"
        );
    }

    #[test]
    fn truncated_and_trailing_inputs_are_errors() {
        let bytes = two_table_w3u();
        assert_eq!(
            read_unit_fields(&bytes[..bytes.len() - 1]),
            Err(UnitFieldsError::Truncated {
                offset: bytes.len() - 4,
                needed: 1,
            })
        );
        let mut extended = bytes.clone();
        extended.push(0);
        assert_eq!(
            read_unit_fields(&extended),
            Err(UnitFieldsError::TrailingBytes {
                pos: bytes.len(),
                len: bytes.len() + 1,
            })
        );
    }
}

#[cfg(test)]
mod object_table_tests {
    use super::*;

    fn unpack_dir() -> Option<std::path::PathBuf> {
        let mut here = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        loop {
            let candidate = here.join("waves/ordr-2331-rules/unpack");
            if candidate.join("war3map.w3u").is_file() {
                return Some(candidate);
            }
            if !here.pop() {
                return None;
            }
        }
    }

    #[test]
    fn the_shared_parser_matches_the_oracle_counts_and_keys() {
        let Some(unpack) = unpack_dir() else {
            eprintln!("SKIP the_shared_parser_matches_the_oracle_counts_and_keys: unpack missing");
            return;
        };
        let w3u = parse_w3u(&std::fs::read(unpack.join("war3map.w3u")).unwrap()).unwrap();
        assert_eq!(w3u.entries.len(), 1408);
        let hpea = w3u.get("hpea").expect("in-place entry keyed by original");
        assert!(!hpea.modified);
        assert_eq!(
            w3u.string_field("hpea", "uabi"),
            Some("A907,A0TA,A0TC,A0TE,A0TF,A0TG,A0TH,Avul")
        );

        let w3a = parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).unwrap()).unwrap();
        assert_eq!(w3a.entries.len(), 1683);
        assert_eq!(w3a.real_field("Ane2", "Neu1@1"), Some(99999.0));
        assert_eq!(w3a.string_field("Ane2", "acat"), Some(""));

        let w3t = parse_w3t(&std::fs::read(unpack.join("war3map.w3t")).unwrap()).unwrap();
        assert_eq!(w3t.entries.len(), 15);
        assert!(w3t.get("I093").expect("I093").modified);
        assert_eq!(w3t.string_field("I093", "iabi"), Some("A0WM"));

        let w3q = parse_w3q(&std::fs::read(unpack.join("war3map.w3q")).unwrap()).unwrap();
        assert_eq!(w3q.entries.len(), 110);
        assert_eq!(
            w3q.string_field("Rhra", "gar1@1"),
            Some("ReplaceableTextures\\CommandButtons\\BTNHumanCaptureFlag.blp")
        );

        let w3d = parse_w3d(&std::fs::read(unpack.join("war3map.w3d")).unwrap()).unwrap();
        assert_eq!(w3d.entries.len(), 39);
        assert_eq!(w3d.real_field("YSlt", "dfxr"), Some(0.0));
    }

    #[test]
    fn leveled_and_unleveled_fields_land_under_the_right_keys() {
        // "war3map.w3a" style leveled container and the w3u style without a level word.
        let leveled = {
            let mut bytes = Vec::new();
            bytes.extend(2u32.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(b"orig");
            bytes.extend(b"new1");
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(b"neu1");
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(f32::to_bits(1.5).to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            bytes
        };
        let table = parse_w3a(&leveled).expect("leveled parses");
        assert_eq!(table.real_field("new1", "neu1@1"), Some(1.5));

        let unleveled = {
            let mut bytes = Vec::new();
            bytes.extend(2u32.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(b"orig");
            bytes.extend(b"new1");
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(b"ugol");
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(7i32.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            bytes
        };
        let table = parse_w3t(&unleveled).expect("unleveled parses");
        assert_eq!(table.int_field("new1", "ugol"), Some(7));
    }
}
