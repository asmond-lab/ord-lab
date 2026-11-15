//! Citations as the unit of truth.
//!
//! Every rule the simulator encodes carries the map line it came from. [`CitedRule::verify`]
//! re-reads the actual script and fails on any drift, so the port cannot quietly encode a
//! remembered rule that the recovered script does not contain.
//!
//! # The comparison rule (parity with the Python oracle)
//!
//! Python's normative check is a **raw substring test over the whole corpus**, with no
//! normalisation:
//!
//! ```python
//! # tests/test_all_citations_resolve.py
//! missing = [s for s in snippets if s not in script and s not in strings]
//! # ordr/shop_h062.py::Cite.verify
//! return self.snippet.encode('utf8') in _script()
//! ```
//!
//! A snippet may be multi-line, may match inside a comment or a string literal, and is compared
//! byte for byte: no trimming, no lowercasing, no whitespace collapsing, no `\r` stripping.
//!
//! This port keeps that rule and strengthens it with the line claim: the cited line number is
//! part of the citation, so the snippet's first occurrence at or after the start of line `line`
//! must begin **on** line `line`. A snippet that resolves somewhere else in the file is rejected,
//! which is exactly what "re-reads those lines" means. `scripts/audit_rules.py` computes the same
//! line (the 1-based line of the snippet's first occurrence), so a citation that verifies here
//! verifies there and vice versa.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::unpack::{load_script, load_wts, SCRIPT_FILE, WTS_FILE};

/// One source line a rule depends on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cite {
    /// File the line belongs to, e.g. `war3map-recovered.j`.
    pub source: String,
    /// 1-based line number.
    pub line: u32,
    /// Exact text that must appear starting on that line.
    pub snippet: String,
}

impl Cite {
    pub fn new(source: impl Into<String>, line: u32, snippet: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            line,
            snippet: snippet.into(),
        }
    }

    /// Verify this citation against the text of one corpus file (the caller picks the file).
    pub fn verify(&self, text: &str) -> Result<(), CiteError> {
        check_line(&self.source, self.line, &self.snippet, text)
    }

    /// Verify this citation against `text` and require the citation to name `source`.
    pub fn verify_source(&self, source: &str, text: &str) -> Result<(), CiteError> {
        if self.source != source {
            return Err(CiteError::SourceMismatch {
                expected: source.to_owned(),
                actual: self.source.clone(),
            });
        }
        self.verify(text)
    }
}

/// A rule plus the lines that justify it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitedRule {
    pub text: String,
    pub cites: Vec<Cite>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CiteError {
    #[error("rule has no citations, so nothing justifies it: {text}")]
    NoCites { text: String },
    #[error("citation on line {line} of {file} has an empty snippet")]
    EmptySnippet { file: String, line: u32 },
    #[error("citation line {line} of {file} is outside a text with {total} lines")]
    LineOutOfRange {
        file: String,
        line: u32,
        total: usize,
    },
    #[error(
        "line {line} of {file} does not start the cited snippet {snippet:?}; the line text is {actual:?}"
    )]
    SnippetMissing {
        file: String,
        line: u32,
        snippet: String,
        actual: String,
    },
    #[error("citation names source {expected:?} but the verifier was given {actual:?}")]
    SourceMismatch { expected: String, actual: String },
    #[error("citation names source {file:?}, which is not in the corpus")]
    UnknownSource { file: String },
}

/// The two unpack text files a snippet may resolve in, decoded exactly like Python.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Corpus {
    pub script: String,
    pub wts: String,
}

impl Corpus {
    /// Read and decode `war3map-recovered.j` and `war3map.wts` from an unpack directory.
    pub fn load(unpack: &Path) -> io::Result<Self> {
        Ok(Self {
            script: load_script(unpack)?,
            wts: load_wts(unpack)?,
        })
    }

    /// The text of a named corpus file, if the corpus knows it.
    pub fn text(&self, source: &str) -> Option<&str> {
        match source {
            SCRIPT_FILE => Some(&self.script),
            WTS_FILE => Some(&self.wts),
            _ => None,
        }
    }

    /// Python's corpus predicate: `snippet in script or snippet in wts`, raw and unnormalised.
    pub fn resolves(&self, snippet: &str) -> bool {
        self.script.contains(snippet) || self.wts.contains(snippet)
    }
}

impl CitedRule {
    pub fn new(text: impl Into<String>, cites: Vec<Cite>) -> Self {
        Self {
            text: text.into(),
            cites,
        }
    }

    /// Verify every citation against `script`, ignoring each citation's `source` name.
    ///
    /// This is the plain signature from the port's task: the caller passes the text it wants the
    /// lines re-read from. Use [`CitedRule::verify_in`] when citations may name either corpus file.
    pub fn verify(&self, script: &str) -> Result<(), CiteError> {
        self.require_cites()?;
        for cite in &self.cites {
            check_line(&cite.source, cite.line, &cite.snippet, script)?;
        }
        Ok(())
    }

    /// Verify every citation against the corpus file it names.
    pub fn verify_in(&self, corpus: &Corpus) -> Result<(), CiteError> {
        self.require_cites()?;
        for cite in &self.cites {
            let text = corpus
                .text(&cite.source)
                .ok_or_else(|| CiteError::UnknownSource {
                    file: cite.source.clone(),
                })?;
            check_line(&cite.source, cite.line, &cite.snippet, text)?;
        }
        Ok(())
    }

    /// Verify every citation against `text` and require every citation to name `source`.
    pub fn verify_source(&self, source: &str, text: &str) -> Result<(), CiteError> {
        self.require_cites()?;
        for cite in &self.cites {
            cite.verify_source(source, text)?;
        }
        Ok(())
    }

    fn require_cites(&self) -> Result<(), CiteError> {
        if self.cites.is_empty() {
            return Err(CiteError::NoCites {
                text: self.text.clone(),
            });
        }
        Ok(())
    }
}

/// Python's `str.splitlines()` reports 86735 script lines; this port splits on `\n` only and keeps
/// a trailing empty line, which is what makes `len(script.split('\n'))` `86736`. Line numbering is
/// identical either way for a line that contains text.
fn total_lines(text: &str) -> usize {
    text.split('\n').count()
}

/// Byte offset at which line `line` (1-based) starts, plus its text without the trailing `\n`.
///
/// `\r` is deliberately kept: the wts is CRLF and the citation rule does not normalise it.
fn line_at(text: &str, line: u32) -> Option<(usize, &str)> {
    if line == 0 {
        return None;
    }
    let mut start = 0usize;
    for (index, part) in text.split('\n').enumerate() {
        if index + 1 == line as usize {
            return Some((start, part));
        }
        start += part.len() + 1;
    }
    None
}

/// The exact comparison: raw substring, anchored to the cited line.
fn check_line(source: &str, line: u32, snippet: &str, text: &str) -> Result<(), CiteError> {
    if snippet.is_empty() {
        return Err(CiteError::EmptySnippet {
            file: source.to_owned(),
            line,
        });
    }
    let Some((start, line_text)) = line_at(text, line) else {
        return Err(CiteError::LineOutOfRange {
            file: source.to_owned(),
            line,
            total: total_lines(text),
        });
    };
    // `find` from the start of the cited line returns the first occurrence at or after it. Accept
    // the snippet only when that occurrence begins on the cited line (a multi-line snippet may of
    // course continue past it); an occurrence on a later line is a wrong-line citation.
    match text[start..].find(snippet) {
        Some(offset) if offset <= line_text.len() => Ok(()),
        _ => Err(CiteError::SnippetMissing {
            file: source.to_owned(),
            line,
            snippet: snippet.to_owned(),
            actual: line_text.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "\
function Mto takes integer gto,integer Zto returns integer
local integer uto=ERo(gto,Zto)
set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
endfunction
set Gv=32";

    fn rule(line: u32, snippet: &str) -> CitedRule {
        CitedRule::new(
            "shared-OI step",
            vec![Cite::new(SCRIPT_FILE, line, snippet)],
        )
    }

    #[test]
    fn matching_line_verifies() {
        rule(3, "set OI=ModuloInteger($10dcd*OI+1,$7fffffff)")
            .verify(SCRIPT)
            .expect("citation should verify");
        rule(1, "function Mto").verify(SCRIPT).unwrap();
        rule(5, "set Gv=32").verify(SCRIPT).unwrap();
    }

    #[test]
    fn a_mid_line_snippet_verifies_without_trimming() {
        rule(3, "ModuloInteger($10dcd").verify(SCRIPT).unwrap();
        rule(2, "ERo(gto,Zto)").verify(SCRIPT).unwrap();
    }

    #[test]
    fn a_multi_line_snippet_verifies_when_it_starts_on_the_cited_line() {
        rule(2, "local integer uto=ERo(gto,Zto)\nset OI=ModuloInteger")
            .verify(SCRIPT)
            .unwrap();
    }

    // --- the four required negative cases ---------------------------------

    #[test]
    fn a_snippet_that_is_not_in_the_cited_line_fails() {
        assert_eq!(
            rule(3, "set Gv=32").verify(SCRIPT),
            Err(CiteError::SnippetMissing {
                file: SCRIPT_FILE.to_owned(),
                line: 3,
                snippet: "set Gv=32".to_owned(),
                actual: "set OI=ModuloInteger($10dcd*OI+1,$7fffffff)".to_owned(),
            })
        );
    }

    #[test]
    fn a_line_past_the_end_fails() {
        assert_eq!(
            rule(99, "set OI").verify(SCRIPT),
            Err(CiteError::LineOutOfRange {
                file: SCRIPT_FILE.to_owned(),
                line: 99,
                total: 5,
            })
        );
    }

    #[test]
    fn line_zero_fails() {
        assert_eq!(
            rule(0, "function Mto").verify(SCRIPT),
            Err(CiteError::LineOutOfRange {
                file: SCRIPT_FILE.to_owned(),
                line: 0,
                total: 5,
            })
        );
    }

    #[test]
    fn an_empty_snippet_fails() {
        assert_eq!(
            rule(3, "").verify(SCRIPT),
            Err(CiteError::EmptySnippet {
                file: SCRIPT_FILE.to_owned(),
                line: 3,
            })
        );
    }

    #[test]
    fn a_snippet_that_lives_on_a_different_line_fails() {
        // `set Gv=32` is line 5; citing line 3 must not pass just because the text exists.
        assert!(matches!(
            rule(3, "set Gv=32").verify(SCRIPT),
            Err(CiteError::SnippetMissing { line: 3, .. })
        ));
        // The same for a multi-line snippet cited one line late.
        assert!(matches!(
            rule(3, "local integer uto=ERo(gto,Zto)\nset OI=ModuloInteger").verify(SCRIPT),
            Err(CiteError::SnippetMissing { line: 3, .. })
        ));
    }

    #[test]
    fn the_comparison_does_not_normalise() {
        // Extra whitespace, a CRLF fragment, and a case change are all different text.
        for fragment in ["set  Gv=32", "set Gv=32\r", "SET Gv=32", " set Gv=32"] {
            assert!(
                matches!(
                    rule(5, fragment).verify(SCRIPT),
                    Err(CiteError::SnippetMissing { .. })
                ),
                "{fragment:?} must not verify"
            );
        }
    }

    #[test]
    fn an_ambiguous_snippet_verifies_on_either_true_line() {
        let script = "alpha\nbeta\nalpha\n";
        rule(1, "alpha").verify(script).unwrap();
        rule(3, "alpha").verify(script).unwrap();
        assert!(matches!(
            rule(2, "alpha").verify(script),
            Err(CiteError::SnippetMissing { .. })
        ));
    }

    #[test]
    fn a_rule_without_citations_fails() {
        let bare = CitedRule::new("unproven", Vec::new());
        assert!(matches!(
            bare.verify(SCRIPT),
            Err(CiteError::NoCites { .. })
        ));
    }

    #[test]
    fn source_names_are_checked_against_the_corpus() {
        let cited = rule(1, "function Mto");
        assert!(cited.verify_source(SCRIPT_FILE, SCRIPT).is_ok());
        assert!(matches!(
            cited.verify_source(WTS_FILE, SCRIPT),
            Err(CiteError::SourceMismatch { .. })
        ));

        let corpus = Corpus {
            script: SCRIPT.to_owned(),
            wts: String::new(),
        };
        assert!(cited.verify_in(&corpus).is_ok());

        let missing = CitedRule::new(
            "unknown source",
            vec![Cite::new("war3map.unknown", 1, "function Mto")],
        );
        assert_eq!(
            missing.verify_in(&corpus),
            Err(CiteError::UnknownSource {
                file: "war3map.unknown".to_owned()
            })
        );
    }

    #[test]
    fn corpus_lookup_and_resolves_use_the_raw_files() {
        let corpus = Corpus {
            script: SCRIPT.to_owned(),
            wts: "\u{feff}STRING 0\r\n".to_owned(),
        };
        assert_eq!(corpus.text(SCRIPT_FILE), Some(SCRIPT));
        assert_eq!(corpus.text(WTS_FILE), Some("\u{feff}STRING 0\r\n"));
        assert_eq!(corpus.text("other"), None);
        assert!(corpus.resolves("set Gv=32"));
        assert!(corpus.resolves("\u{feff}STRING 0"));
        assert!(corpus.resolves("STRING 0\r\n"));
        assert!(!corpus.resolves("STRING 0\n"), "the wts is CRLF");
    }
}
