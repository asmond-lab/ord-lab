//! Map-unpack text loaders and the JASS literal helpers every parser shares.
//!
//! The Python oracle reads the unpacked map as
//! `(UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")`
//! (`ordr/objects.py`, `ordr/fusion.py`, `tests/test_all_citations_resolve.py`). Both files are
//! decoded with `errors="replace"`, which substitutes one U+FFFD per maximal invalid subsequence.
//! [`String::from_utf8_lossy`] follows the same maximal-subpart rule, so the loader here is
//! byte-identical to Python on this map (proven against the oracle in
//! `tests/loader_parity.rs`).
//!
//! Two facts the parity test pins down:
//!
//! * `war3map-recovered.j` is valid UTF-8 and has **no** BOM; its first line is `globals`.
//! * `war3map.wts` starts with a UTF-8 BOM and is **not** valid UTF-8 (3 invalid sequences). Python's
//!   `utf-8` codec keeps the BOM as U+FEFF rather than stripping it, so [`load_wts`] must too; a
//!   BOM-stripping reader would change every offset and line of the string table.
//!
//! The script is LF-only and the string table is CRLF, and both facts are load-bearing: every parser
//! in this crate is oriented on `\n` (`fusion::parse_recipes` looks for `,1,true)\nset Hj=$`), and
//! the contract's citations are raw substrings, so `\r` must survive on the wts side. The repository
//! pins those endings in `.gitattributes`, because a Windows checkout made with `core.autocrlf=true`
//! rewrites the script to CRLF and would otherwise read a different corpus. [`load_wts`] never
//! normalises, and [`load_script`] only folds a CRLF that such a checkout left behind back to `\n`.

use std::fs;
use std::io;
use std::path::Path;

/// Recovered JASS source in the unpack directory.
pub const SCRIPT_FILE: &str = "war3map-recovered.j";
/// Trigger string table in the unpack directory.
pub const WTS_FILE: &str = "war3map.wts";

/// Decode bytes exactly as Python's `bytes.decode("utf-8", "replace")`.
///
/// A leading BOM is preserved as U+FEFF; nothing is trimmed or line-end normalised.
pub fn decode_lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn load(dir: &Path, file: &str) -> io::Result<String> {
    Ok(decode_lossy(&fs::read(dir.join(file))?))
}

/// Load `war3map-recovered.j` from an unpack directory, lossy UTF-8, BOM preserved, CRLF folded.
///
/// The committed script is LF-only (`.gitattributes` pins it), so on a canonical checkout this is
/// the file byte for byte. A Windows working copy made with `core.autocrlf=true` carries CRLF until
/// git rewrites the file, and folding it here keeps one commit reading one corpus on every host
/// rather than silently reading zero recipes. Nothing else is normalised.
pub fn load_script(unpack: &Path) -> io::Result<String> {
    Ok(fold_crlf(load(unpack, SCRIPT_FILE)?))
}

/// Fold a `\r` that precedes a `\n` out of the script; a lone `\r` is not a line ending here.
fn fold_crlf(text: String) -> String {
    if text.contains("\r\n") {
        text.replace("\r\n", "\n")
    } else {
        text
    }
}

/// Load `war3map.wts` from an unpack directory, lossy UTF-8, BOM preserved.
pub fn load_wts(unpack: &Path) -> io::Result<String> {
    load(unpack, WTS_FILE)
}

/// Python's `jass_rawcode(value)` (`ordr/objects.py:9`):
/// `value.to_bytes(4, "big").decode("latin1")`.
pub fn jass_rawcode(value: u32) -> String {
    value
        .to_be_bytes()
        .iter()
        .map(|&byte| char::from(byte))
        .collect()
}

/// A malformed hex string, mirroring what `bytes.fromhex` rejects.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HexError {
    #[error("fromhex() argument has an odd number of digits")]
    OddLength,
    #[error("non-hexadecimal digit found in fromhex() argument at byte {position}")]
    InvalidDigit { position: usize },
}

/// Python's `_h(hexval)` (`ordr/fusion.py`, `ordr/action_inventory.py::_rc`):
/// `bytes.fromhex(hexval).decode("latin1")`.
///
/// `bytes.fromhex` ignores ASCII whitespace between digits and requires an even number of hex
/// digits; the decoded bytes are then widened one-to-one to chars.
pub fn h(hexval: &str) -> Result<String, HexError> {
    let mut digits = Vec::with_capacity(hexval.len());
    for (position, ch) in hexval.char_indices() {
        if ch.is_ascii_whitespace() {
            continue;
        }
        let digit = ch.to_digit(16).ok_or(HexError::InvalidDigit { position })?;
        digits.push(digit as u8);
    }
    if digits.len() % 2 != 0 {
        return Err(HexError::OddLength);
    }
    Ok(digits
        .chunks_exact(2)
        .map(|pair| char::from(pair[0] * 16 + pair[1]))
        .collect())
}

/// A literal Python's `int()` would reject, or a value outside `i64`.
///
/// JASS integers are 32-bit, so every literal the map uses fits. Python's `int` is unbounded; this
/// port reports [`JassIntError::Overflow`] instead of silently wrapping.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JassIntError {
    #[error("invalid integer literal {literal:?}: no digits")]
    Empty { literal: String },
    #[error("invalid integer literal {literal:?}: non-digit at byte {position}")]
    InvalidDigit { literal: String, position: usize },
    #[error("integer literal {literal:?} does not fit in i64")]
    Overflow { literal: String },
}

/// Python's `_jass_int(literal)` (`ordr/fusion.py:30`):
///
/// ```python
/// return int(literal[1:], 16) if literal.startswith("$") else int(literal)
/// ```
///
/// `$` selects base 16, a bare literal is decimal. Beyond the map's own two shapes, this mirrors
/// the parts of `int()` the parsers can see: surrounding whitespace, an optional sign, underscores
/// between digits, and a `0x` prefix in hex mode.
pub fn jass_int(literal: &str) -> Result<i64, JassIntError> {
    let trimmed = literal.trim();
    let (radix, body) = match trimmed.strip_prefix('$') {
        Some(rest) => (16, rest.trim()),
        None => (10, trimmed),
    };
    parse_int(literal, body, radix)
}

fn parse_int(original: &str, body: &str, radix: u32) -> Result<i64, JassIntError> {
    let fail = |position| JassIntError::InvalidDigit {
        literal: original.to_owned(),
        position,
    };
    if body.is_empty() {
        return Err(JassIntError::Empty {
            literal: original.to_owned(),
        });
    }
    let (negative, digits) = match body.as_bytes()[0] {
        b'+' => (false, &body[1..]),
        b'-' => (true, &body[1..]),
        _ => (false, body),
    };
    let digits = if radix == 16 && (digits.starts_with("0x") || digits.starts_with("0X")) {
        &digits[2..]
    } else {
        digits
    };

    let mut value: i64 = 0;
    let mut previous_was_digit = false;
    for (position, ch) in digits.char_indices() {
        if ch == '_' {
            // Python accepts a single underscore only between digits.
            if !previous_was_digit {
                return Err(fail(position));
            }
            previous_was_digit = false;
            continue;
        }
        let digit = i64::from(ch.to_digit(radix).ok_or_else(|| fail(position))?);
        value = value
            .checked_mul(radix as i64)
            .and_then(|current| {
                if negative {
                    current.checked_sub(digit)
                } else {
                    current.checked_add(digit)
                }
            })
            .ok_or_else(|| JassIntError::Overflow {
                literal: original.to_owned(),
            })?;
        previous_was_digit = true;
    }
    if !previous_was_digit {
        return Err(JassIntError::Empty {
            literal: original.to_owned(),
        });
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rawcode_is_the_four_big_endian_bytes_as_latin1() {
        assert_eq!(jass_rawcode(0x6830_3033), "h003");
        assert_eq!(jass_rawcode(0x4130_544f), "A0TO");
        // `o01V` from the map's `set hp[10]=$6f303156`.
        assert_eq!(jass_rawcode(0x6f30_3156), "o01V");
    }

    #[test]
    fn h_decodes_eight_hex_digits_to_a_four_char_rawcode() {
        assert_eq!(h("6830304d").unwrap(), "h00M");
        assert_eq!(h("474f4c44").unwrap(), "GOLD");
        assert_eq!(h("5550554e").unwrap(), "UPUN");
        // Latin-1 widening, not UTF-8 decoding.
        assert_eq!(h("ec9786ec").unwrap(), "\u{ec}\u{97}\u{86}\u{ec}");
        // bytes.fromhex ignores ASCII whitespace.
        assert_eq!(h(" 68 30 30 4d ").unwrap(), "h00M");
        assert_eq!(
            h("6830304").unwrap_err(),
            HexError::OddLength,
            "bytes.fromhex rejects an odd digit count"
        );
        assert!(matches!(
            h("6830zz").unwrap_err(),
            HexError::InvalidDigit { .. }
        ));
    }

    #[test]
    fn jass_int_reads_hex_with_a_dollar_prefix() {
        assert_eq!(jass_int("$1388").unwrap(), 5000);
        assert_eq!(jass_int("$2710").unwrap(), 10000);
        assert_eq!(jass_int("$7530").unwrap(), 30000);
        assert_eq!(jass_int("$7fffffff").unwrap(), 2_147_483_647);
        assert_eq!(jass_int("$52303042").unwrap(), 0x5230_3042);
        // Python: int("0x1f", 16) == 31.
        assert_eq!(jass_int("$0x1f").unwrap(), 31);
        // Python: int("-5", 16) == -5.
        assert_eq!(jass_int("$-5").unwrap(), -5);
    }

    #[test]
    fn jass_int_reads_bare_literals_as_decimal() {
        assert_eq!(jass_int("1388").unwrap(), 1388);
        assert_eq!(jass_int("0").unwrap(), 0);
        assert_eq!(jass_int("50").unwrap(), 50);
        assert_eq!(jass_int("+7").unwrap(), 7);
        assert_eq!(jass_int("-7").unwrap(), -7);
        assert_eq!(jass_int(" 1388 ").unwrap(), 1388);
        assert_eq!(jass_int("1_000").unwrap(), 1000);
        // `abc` is a valid *hex* token in the map's regex, but a bare literal is decimal, so
        // Python's int("abc") raises. The port must raise too instead of reading it as hex.
        assert!(jass_int("abc").is_err());
        assert!(jass_int("1388a").is_err());
    }

    #[test]
    fn jass_int_rejects_invalid_literals() {
        for literal in [
            "", "$", " ", "$ ", "0x", "$0x", "_1", "1_", "1__", "1__0", "-", "+",
        ] {
            assert!(
                jass_int(literal).is_err(),
                "{literal:?} should be rejected like Python's int()"
            );
        }
        assert_eq!(
            jass_int("").unwrap_err(),
            JassIntError::Empty {
                literal: String::new()
            }
        );
        assert!(matches!(
            jass_int("$zz").unwrap_err(),
            JassIntError::InvalidDigit { .. }
        ));
        assert!(matches!(
            jass_int("9223372036854775808").unwrap_err(),
            JassIntError::Overflow { .. }
        ));
    }

    #[test]
    fn lossy_decoding_preserves_a_bom_and_replaces_invalid_bytes() {
        let decoded = decode_lossy(b"\xef\xbb\xbfSTRING 0\r\n");
        assert_eq!(decoded, "\u{feff}STRING 0\r\n");
        assert_eq!(decode_lossy(b"a\xffb"), "a\u{fffd}b");
        assert_eq!(decode_lossy(b"a\xff\xfeb"), "a\u{fffd}\u{fffd}b");
    }

    /// A `core.autocrlf=true` checkout turns the script's `\n` into CRLF, and `parse_recipes`'s
    /// `,1,true)\nset Hj=$` head then matches nothing: the map reads zero recipes instead of
    /// failing. The script loader folds it back, so the corpus text does not depend on the host.
    #[test]
    fn the_script_loader_folds_a_crlf_checkout_back_to_lf() {
        let lf = "call SaveBoolean(ok,$68303031,1,true)\nset Hj=$68303031\n";
        let crlf = lf.replace('\n', "\r\n");
        assert_eq!(fold_crlf(crlf), lf);
        assert_eq!(fold_crlf(lf.to_owned()), lf, "an LF script is left alone");
        // Only a CR that precedes a LF is a line ending; a lone CR survives.
        assert_eq!(fold_crlf("a\rb\n".to_owned()), "a\rb\n");
    }
}
