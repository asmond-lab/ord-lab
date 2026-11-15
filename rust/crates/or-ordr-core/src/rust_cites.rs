//! Audit the map citations that the Rust simulator carries in its own comments and prose.
//!
//! [`crate::cite`] re-reads the citations that were lifted from the Python rule tables. That
//! leaves the second half of requirement (1) unproven: the implementation itself is full of
//! `:49385`-style claims in comments, and nothing checked them. This module checks them.
//!
//! It scans every `.rs` file under `crates/<crate>/src/`, extracts the citation tokens of the
//! shapes this port uses, and resolves each one against the recovered script line by line.
//!
//! # What counts as a citation
//!
//! * `:4117`, `:4111-:4119`, `:49385-49403` - a bare line or range, source implied.
//! * `:4117 \`set OI=...\`` - a line plus a backtick-quoted snippet.
//! * `` `\`:22165\` \`20 + R2I(1.5 * Dk)\` `` - a wrapped token plus a snippet span.
//! * `` `\`:62327  if ffo==65 then\` `` - a token inside a span whose tail is the quote.
//! * `//! :4111 function Mto takes ...` inside a ```` ```text ```` fence - a comment line that is
//!   exactly token plus verbatim map text.
//! * `war3map-recovered.j:4117`, `map:4117` - an explicit source.
//!
//! A token whose prefix is another file (`env.py:345`, `navi:UPo:1`) is not a map citation and
//! is ignored. A token that names a *different* `war3map.*` file, or whose backticked source is
//! not [`RECOVERED_SCRIPT`], is reported as a failure: the recovered script is the only source of
//! truth this port accepts.
//!
//! Snippets are compared with the same rule as [`crate::cite`]: the raw backtick contents must
//! occur on the cited line, byte for byte, with no case folding or whitespace collapsing. The one
//! relaxation is the span-tail form (`` `\`:62327  if ffo==65 then\` ``), where the spaces that
//! separate the token from its quote are trimmed before the comparison; an exact verbatim quote is
//! preferred and is what most of the tree uses. A paraphrased quote therefore fails, which is the
//! point - it is exactly the class of drift that a plausible-looking citation hides.
//!
//! # What this proves, and what it does not
//!
//! A passing audit proves a **necessary** condition only:
//!
//! * the cited line number is in `1..=line_count`;
//! * a quoted snippet occurs on that exact line;
//! * a range is ordered and inside the file;
//! * the citation does not point at another map.
//!
//! It does **not** prove that the Rust code implements what the cited line means. It cannot:
//! no comment-to-code equivalence is checked here. A bare `:4117` with no quoted snippet proves
//! only that line 4117 exists, not that it says what the surrounding comment claims, so bare
//! citations are counted separately and reported as the weaker evidence they are. A snippet that
//! matches proves the cited line contains those bytes, not that the surrounding Rust logic is
//! faithful to the rule.
//!
//! Scope limits:
//!
//! * only `.rs` files under `crates/*/src/` are scanned; `tests/`, `golden.json` and other
//!   fixtures are deliberately out of scope, and this module's own test fixtures are skipped;
//! * citations are read from `//`, `//!`, `///` and `/* */` comments and from ordinary string
//!   literals (prose and test-module literals included), because the rule census lives in Rust
//!   string constants as well as in comments;
//! * the lexer ignores character literals, so a `//` inside `'"'` is not modelled;
//! * one comment line is one segment: a snippet cannot span two comment lines;
//! * the 500-odd citation tokens in `audit.rs`'s prose strings are rule-census prose, not code
//!   comments; they are included, so a bare ratio over the whole report mixes the two.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::objects::{ObjectTable, ObjectValue};

/// The only script the simulator may cite.
pub const RECOVERED_SCRIPT: &str = "war3map-recovered.j";

/// Where a citation token was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A `//`, `//!`, `///` or `/* */` comment.
    Comment,
    /// An ordinary string literal (prose, a constant, or a test-module literal).
    StringLiteral,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::StringLiteral => "string",
        }
    }
}

/// Why one citation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// The cited line (or a range endpoint) is outside `1..=line_count`.
    OutOfRange,
    /// A range whose end is before its start.
    RangeInverted,
    /// A quoted snippet is not present on the cited line.
    SnippetMismatch,
    /// The citation names a map other than [`RECOVERED_SCRIPT`].
    ForeignMap,
}

impl FailureKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OutOfRange => "out-of-range",
            Self::RangeInverted => "range-inverted",
            Self::SnippetMismatch => "snippet-mismatch",
            Self::ForeignMap => "foreign-map",
        }
    }
}

/// One citation that did not verify.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// Source file, relative to the scan root.
    pub file: String,
    /// 1-based line inside the source file.
    pub file_line: u32,
    /// Whether the token sat in a comment or a string literal.
    pub origin: Origin,
    /// First cited map line.
    pub cited_line: u32,
    /// Last cited map line, for a range citation.
    pub cited_end: Option<u32>,
    /// The quoted snippet, when the citation carried one.
    pub snippet: Option<String>,
    /// Why it failed.
    pub reason: FailureKind,
    /// Other map lines that contain the quoted snippet, capped at three. Empty when the snippet
    /// occurs nowhere (an invented or paraphrased quote).
    pub found_at: Vec<u32>,
    /// What the cited line actually says, for a snippet mismatch, capped at 200 characters.
    pub actual: Option<String>,
}

/// Counters shared by the whole report and each file row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Citations resolved against the recovered script.
    pub total: usize,
    /// In-range citations; a snippet, when present, also matched.
    pub verified: usize,
    /// Verified citations with no quoted snippet (line existence only).
    pub no_snippet: usize,
    /// Citations written as a range `A-B`.
    pub ranges: usize,
    pub out_of_range: usize,
    pub snippet_mismatch: usize,
    pub foreign_map: usize,
}

impl Counts {
    /// Verified citations whose quoted snippet matched the cited line.
    pub fn snippet_backed(&self) -> usize {
        self.verified - self.no_snippet
    }

    fn record_failure(&mut self, kind: FailureKind) {
        match kind {
            FailureKind::OutOfRange | FailureKind::RangeInverted => self.out_of_range += 1,
            FailureKind::SnippetMismatch => self.snippet_mismatch += 1,
            FailureKind::ForeignMap => self.foreign_map += 1,
        }
    }
}

/// Per-file counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReport {
    pub file: String,
    pub counts: Counts,
}

/// The result of one audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustCiteReport {
    pub script: String,
    pub script_lines: usize,
    pub files_scanned: usize,
    pub counts: Counts,
    /// Tokens that name a Python module, a registry key, or another non-map file.
    pub ignored_non_map: usize,
    pub files: Vec<FileReport>,
    pub failures: Vec<Failure>,
}

impl RustCiteReport {
    pub fn is_clean(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Scan `root/<crate>/src/**/*.rs` and verify every citation against `script_text`.
///
/// `root` is the directory that holds the crate directories, normally `rust/crates`;
/// `script_label` is how the report names the script.
pub fn audit_tree(
    root: &Path,
    script_label: &str,
    script_text: &str,
) -> io::Result<RustCiteReport> {
    let paths = collect_sources(root)?;
    let mut sources = Vec::with_capacity(paths.len());
    for path in paths {
        // This module's own tests contain deliberate wrong citations; auditing them would report
        // the fixtures, not the tree.
        if path.file_name().is_some_and(|name| name == "rust_cites.rs") {
            continue;
        }
        let text = fs::read_to_string(&path)
            .map_err(|err| io::Error::new(err.kind(), format!("{}: {err}", path.display())))?;
        let display = path.to_string_lossy().replace('\\', "/");
        sources.push((display, text));
    }
    Ok(audit_sources(
        &sources,
        script_text,
        script_label.to_owned(),
    ))
}

/// Verify the given in-memory sources. Used by [`audit_tree`] and by the unit tests.
pub fn audit_sources(
    sources: &[(String, String)],
    script_text: &str,
    script_name: String,
) -> RustCiteReport {
    let lines: Vec<&str> = script_text.split('\n').collect();
    let total = lines.len();

    let mut report = RustCiteReport {
        script: script_name,
        script_lines: total,
        files_scanned: sources.len(),
        counts: Counts::default(),
        ignored_non_map: 0,
        files: Vec::new(),
        failures: Vec::new(),
    };

    for (file, text) in sources {
        let mut counts = Counts::default();
        for segment in segments(text) {
            for raw in parse_segment(&segment) {
                match resolve(&raw, total, &lines) {
                    Resolution::Ignored => report.ignored_non_map += 1,
                    Resolution::Verified { snippet } => {
                        counts.total += 1;
                        counts.verified += 1;
                        if raw.end.is_some() {
                            counts.ranges += 1;
                        }
                        if snippet.is_none() {
                            counts.no_snippet += 1;
                        }
                    }
                    Resolution::Failed {
                        kind,
                        found_at,
                        actual,
                    } => {
                        counts.total += 1;
                        if raw.end.is_some() {
                            counts.ranges += 1;
                        }
                        counts.record_failure(kind);
                        report.failures.push(Failure {
                            file: file.clone(),
                            file_line: segment.line,
                            origin: segment.origin,
                            cited_line: raw.start,
                            cited_end: raw.end,
                            snippet: raw.snippet.clone(),
                            reason: kind,
                            found_at,
                            actual,
                        });
                    }
                }
            }
        }
        report.counts.total += counts.total;
        report.counts.verified += counts.verified;
        report.counts.no_snippet += counts.no_snippet;
        report.counts.ranges += counts.ranges;
        report.counts.out_of_range += counts.out_of_range;
        report.counts.snippet_mismatch += counts.snippet_mismatch;
        report.counts.foreign_map += counts.foreign_map;
        report.files.push(FileReport {
            file: file.clone(),
            counts,
        });
    }

    report
}

/// Every `.rs` file under `root/<crate>/src`, sorted, as paths.
pub fn collect_sources(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut crates: Vec<PathBuf> = fs::read_dir(root)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    crates.sort();
    let mut out = Vec::new();
    for dir in crates {
        let src = dir.join("src");
        if src.is_dir() {
            collect_rs(&src, &mut out)?;
        }
    }
    out.sort();
    Ok(out)
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_rs(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Lexing: turn a Rust file into comment and string-literal segments.
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Segment {
    /// 1-based line of the Rust file the segment text starts on.
    line: u32,
    origin: Origin,
    text: String,
    /// True when the comment marker starts the line, which lets a `:4111 <text>` line be read as
    /// a verbatim quote.
    full_line_comment: bool,
    /// True inside a ```` ```text ```` fence in the doc comment: the place where a whole line is
    /// presented as map text rather than prose.
    fenced: bool,
}

/// Split a source file into comment and string-literal segments, one per line.
///
/// The lexer tracks `"` strings and `/* */` blocks across lines. It does not model raw strings or
/// character literals; the tree has neither in a position where it matters.
fn segments(text: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut in_string = false;
    let mut in_block = false;
    let mut in_fence = false;

    for (index, line) in text.split('\n').enumerate() {
        let number = index as u32 + 1;
        let bytes = line.as_bytes();
        let mut i = 0usize;
        // A string that began on an earlier line starts this line at byte zero.
        let mut string_start = 0usize;
        while i < bytes.len() {
            if in_block {
                match find(&bytes[i..], b"*/") {
                    Some(pos) => {
                        out.push(Segment {
                            line: number,
                            origin: Origin::Comment,
                            text: line[i..i + pos].to_owned(),
                            full_line_comment: false,
                            fenced: in_fence,
                        });
                        in_block = false;
                        i += pos + 2;
                    }
                    None => {
                        out.push(Segment {
                            line: number,
                            origin: Origin::Comment,
                            text: line[i..].to_owned(),
                            full_line_comment: false,
                            fenced: in_fence,
                        });
                        i = bytes.len();
                    }
                }
                continue;
            }
            if in_string {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        out.push(Segment {
                            line: number,
                            origin: Origin::StringLiteral,
                            text: line[string_start..i].to_owned(),
                            full_line_comment: false,
                            fenced: false,
                        });
                        in_string = false;
                        i += 1;
                    }
                    _ => i += 1,
                }
                continue;
            }
            match bytes[i] {
                b'"' => {
                    in_string = true;
                    string_start = i + 1;
                    i += 1;
                }
                b'/' if bytes.get(i + 1) == Some(&b'/') => {
                    let body = line[i + 2..].to_owned();
                    // `//!` and `///` leave their doc marker in the body; a fence marker is what
                    // follows it.
                    let marker_body = body
                        .trim_start()
                        .trim_start_matches(['!', '/'])
                        .trim_start();
                    let marker = marker_body.starts_with("```");
                    out.push(Segment {
                        line: number,
                        origin: Origin::Comment,
                        text: body,
                        full_line_comment: line[..i].trim().is_empty(),
                        fenced: in_fence,
                    });
                    if marker {
                        in_fence = !in_fence;
                    }
                    i = bytes.len();
                }
                b'/' if bytes.get(i + 1) == Some(&b'*') => {
                    in_block = true;
                    i += 2;
                }
                _ => i += 1,
            }
        }
        if in_string {
            out.push(Segment {
                line: number,
                origin: Origin::StringLiteral,
                text: line[string_start.min(line.len())..].to_owned(),
                full_line_comment: false,
                fenced: false,
            });
        }
    }
    out
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

// ---------------------------------------------------------------------------------------------
// Citation extraction.
// ---------------------------------------------------------------------------------------------

/// One citation token found in one segment.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RawCitation {
    /// Text immediately before the colon: `war3map-recovered.j`, `map`, `env.py`, `UPo`, or "".
    prefix: String,
    /// First cited line.
    start: u32,
    /// Last cited line when the token was written as a range.
    end: Option<u32>,
    /// Explicit source name taken from a backticked span next to the token.
    source: Option<String>,
    /// Quoted snippet, already trimmed of surrounding spaces where the grammar allows it.
    snippet: Option<String>,
}

fn parse_segment(segment: &Segment) -> Vec<RawCitation> {
    let text = &segment.text;
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b':' || !bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
            i += 1;
            continue;
        }
        let colon = i;
        let mut prefix_start = colon;
        while prefix_start > 0 && is_reference_byte(bytes[prefix_start - 1]) {
            prefix_start -= 1;
        }
        let prefix = text[prefix_start..colon].to_owned();

        let digits_start = colon + 1;
        let mut j = digits_start;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j - digits_start > 9 {
            i = j;
            continue;
        }
        let start = parse_line(&text[digits_start..j]);

        let mut end = None;
        let mut token_end = j;
        if bytes.get(j) == Some(&b'-') {
            let mut k = j + 1;
            if bytes.get(k) == Some(&b':') {
                k += 1;
            }
            if bytes.get(k).is_some_and(u8::is_ascii_digit) {
                let end_start = k;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k - end_start <= 9 {
                    end = Some(parse_line(&text[end_start..k]));
                    token_end = k;
                }
            }
        }

        let (source, snippet) = parse_quote(segment, colon, token_end);
        out.push(RawCitation {
            prefix,
            start,
            end,
            source,
            snippet,
        });
        i = token_end;
    }
    out
}

fn parse_line(digits: &str) -> u32 {
    digits.parse().unwrap_or(u32::MAX)
}

fn is_reference_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-')
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// Read the source name or snippet that belongs to the token ending at `token_end`.
///
/// The port writes citations in four shapes, and the surrounding punctuation decides which one
/// this is:
///
/// * `` `\`:22165\` \`20 + ...\` `` - a closing backtick, then the snippet span.
/// * `:76918 \`Mto(...)\`` - a bare token, then the snippet span.
/// * `` `\`:62327  if ffo==65 then\` `` - the token opens a span whose tail is the quote.
/// * `//! :4111 function Mto ...` - a whole comment line that is token plus verbatim quote.
fn parse_quote(
    segment: &Segment,
    colon: usize,
    token_end: usize,
) -> (Option<String>, Option<String>) {
    let text = &segment.text;
    let bytes = text.as_bytes();
    let mut source = None;
    let mut snippet = None;

    let backticks_before = text[..colon].bytes().filter(|&byte| byte == b'`').count();
    let inside_span = backticks_before % 2 == 1;

    if bytes.get(token_end) == Some(&b'`') {
        // The token closes its own backtick span; the next span, if any, is the snippet.
        let mut m = token_end + 1;
        while m < bytes.len() && is_space(bytes[m]) {
            m += 1;
        }
        if bytes.get(m) == Some(&b'`') {
            if let Some(close) = find(&bytes[m + 1..], b"`") {
                let span = &text[m + 1..m + 1 + close];
                if is_source_name(span) {
                    source = Some(span.to_owned());
                } else {
                    snippet = Some(span.to_owned());
                }
            }
        }
        return (source, snippet);
    }

    if bytes.get(token_end).is_some_and(|byte| is_space(*byte)) {
        let mut m = token_end;
        while m < bytes.len() && is_space(bytes[m]) {
            m += 1;
        }
        if bytes.get(m) == Some(&b'`') {
            if let Some(close) = find(&bytes[m + 1..], b"`") {
                let span = &text[m + 1..m + 1 + close];
                if is_source_name(span) {
                    source = Some(span.to_owned());
                } else {
                    snippet = Some(span.to_owned());
                }
            }
        } else if inside_span {
            // `:62327  if ffo==65 then` - the tail of the span the token sits in.
            if let Some(close) = find(&bytes[m..], b"`") {
                let tail = text[m..m + close].trim();
                if !tail.is_empty() {
                    snippet = Some(tail.to_owned());
                }
            }
        } else if segment.full_line_comment && segment.fenced && !text[m..].contains('`') {
            // `//! :4111 function Mto ...` inside a ```text fence: a verbatim quote.
            let tail = text[m..].trim();
            if !tail.is_empty() {
                snippet = Some(tail.to_owned());
            }
        }
    }
    (source, snippet)
}

fn is_source_name(span: &str) -> bool {
    span.starts_with("war3map.")
        || span == RECOVERED_SCRIPT
        || (span.starts_with("war3map-") && span.ends_with(".j"))
}

// ---------------------------------------------------------------------------------------------
// Resolution.
// ---------------------------------------------------------------------------------------------

enum Resolution {
    /// A reference to a non-map file (Python module, registry key). Out of scope.
    Ignored,
    Verified {
        snippet: Option<String>,
    },
    Failed {
        kind: FailureKind,
        found_at: Vec<u32>,
        actual: Option<String>,
    },
}

fn resolve(raw: &RawCitation, total: usize, lines: &[&str]) -> Resolution {
    // Only `war3map-recovered.j`, `map`, or an implicit source is in scope.
    let map_prefix = raw.prefix.is_empty() || raw.prefix == "map" || raw.prefix == RECOVERED_SCRIPT;
    if !map_prefix {
        if raw.prefix.starts_with("war3map") {
            return Resolution::Failed {
                kind: FailureKind::ForeignMap,
                found_at: Vec::new(),
                actual: None,
            };
        }
        return Resolution::Ignored;
    }
    if raw
        .source
        .as_deref()
        .is_some_and(|source| source != RECOVERED_SCRIPT)
    {
        return Resolution::Failed {
            kind: FailureKind::ForeignMap,
            found_at: Vec::new(),
            actual: None,
        };
    }

    let start = raw.start as usize;
    let end = raw.end.map(|value| value as usize);
    if let Some(end) = end {
        if end < start {
            return Resolution::Failed {
                kind: FailureKind::RangeInverted,
                found_at: Vec::new(),
                actual: None,
            };
        }
    }
    let last = end.unwrap_or(start);
    if start < 1 || last > total {
        return Resolution::Failed {
            kind: FailureKind::OutOfRange,
            found_at: Vec::new(),
            actual: None,
        };
    }

    let Some(snippet) = raw.snippet.as_deref() else {
        return Resolution::Verified { snippet: None };
    };
    if lines[start - 1].contains(snippet) {
        return Resolution::Verified {
            snippet: Some(snippet.to_owned()),
        };
    }
    let found_at = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains(snippet))
        .map(|(index, _)| index as u32 + 1)
        .take(3)
        .collect();
    let full = lines[start - 1];
    let mut actual: String = full.chars().take(200).collect();
    if full.chars().count() > 200 {
        actual.push_str("...");
    }
    Resolution::Failed {
        kind: FailureKind::SnippetMismatch,
        found_at,
        actual: Some(actual),
    }
}

// ---------------------------------------------------------------------------------------------
// Object-data citations: `war3map.w3u` / `war3map.w3a` fields, which are in the unpack but not on
// a text line. A field citation is `w3u <RAW> <field>=<value>` or `w3a <RAW> <field>@<level>=<value>`
// in a comment or string literal; the verifier re-reads the object file and compares the decoded
// value, not just the field name.
// ---------------------------------------------------------------------------------------------

/// The two object-data files this verifier knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectFile {
    W3u,
    W3a,
}

impl ObjectFile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::W3u => "w3u",
            Self::W3a => "w3a",
        }
    }
}

/// One `w3u`/`w3a` field citation found in a source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectCitation {
    pub file: String,
    pub file_line: u32,
    pub origin: Origin,
    pub object_file: ObjectFile,
    pub raw: String,
    pub field: String,
    pub claimed: String,
    /// `true` for the `w3u-prose` / `w3a-prose` form, which checks a substring of a string field.
    pub prose: bool,
}

/// Why one object citation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectFailureKind {
    /// The token does not parse as `w3u RAW field=value`.
    Malformed,
    /// The rawcode is not in the object file.
    UnknownObject,
    /// The object exists but has no such field.
    MissingField,
    /// The field exists with a different decoded value.
    ValueMismatch,
    /// The field type is not decoded by the object parser.
    UndecodedValue,
    /// A `-prose` citation names a field that is not a string.
    NotAString,
}

impl ObjectFailureKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::UnknownObject => "unknown-object",
            Self::MissingField => "missing-field",
            Self::ValueMismatch => "value-mismatch",
            Self::UndecodedValue => "undecoded-value",
            Self::NotAString => "not-a-string",
        }
    }
}

/// One object citation that did not verify.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectFailure {
    pub file: String,
    pub file_line: u32,
    pub origin: Origin,
    pub object_file: ObjectFile,
    pub raw: String,
    pub field: String,
    pub claimed: String,
    pub reason: ObjectFailureKind,
    /// What the object file actually holds, when the field was found.
    pub actual: Option<String>,
    pub prose: bool,
}

/// Counters for the object citation audit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ObjectCounts {
    pub total: usize,
    pub w3u: usize,
    pub w3a: usize,
    /// Citations that use the `-prose` substring form.
    pub prose: usize,
    pub verified: usize,
    pub malformed: usize,
    pub unknown_object: usize,
    pub missing_field: usize,
    pub value_mismatch: usize,
    pub undecoded: usize,
    pub not_a_string: usize,
}

impl ObjectCounts {
    fn record_failure(&mut self, kind: ObjectFailureKind) {
        match kind {
            ObjectFailureKind::Malformed => self.malformed += 1,
            ObjectFailureKind::UnknownObject => self.unknown_object += 1,
            ObjectFailureKind::MissingField => self.missing_field += 1,
            ObjectFailureKind::ValueMismatch => self.value_mismatch += 1,
            ObjectFailureKind::UndecodedValue => self.undecoded += 1,
            ObjectFailureKind::NotAString => self.not_a_string += 1,
        }
    }
}

/// Per-file counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectFileReport {
    pub file: String,
    pub counts: ObjectCounts,
}

/// The result of one object-data citation audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectCiteReport {
    pub files_scanned: usize,
    pub unit_entries: usize,
    pub ability_entries: usize,
    pub counts: ObjectCounts,
    pub files: Vec<ObjectFileReport>,
    pub failures: Vec<ObjectFailure>,
}

impl ObjectCiteReport {
    pub fn is_clean(&self) -> bool {
        self.failures.is_empty()
    }
}

/// The decoded object tables the verifier reads citations against.
pub struct ObjectTables<'a> {
    pub units: &'a ObjectTable,
    pub abilities: &'a ObjectTable,
    /// `war3map.wts`; `w3a` string fields often hold `TRIGSTR_n` and resolve through this map.
    pub wts: &'a BTreeMap<u32, String>,
}

/// Scan `root/<crate>/src/**/*.rs` and verify every `w3u`/`w3a` field citation against the
/// unpacked object files in `unpack`.
pub fn audit_object_tree(root: &Path, unpack: &Path) -> io::Result<ObjectCiteReport> {
    let read = |name: &str| -> io::Result<Vec<u8>> {
        fs::read(unpack.join(name)).map_err(|err| {
            io::Error::new(err.kind(), format!("{}/{name}: {err}", unpack.display()))
        })
    };
    let to_io = |err: crate::objects::ObjectError| io::Error::other(err.to_string());
    let units = crate::objects::parse_w3u(&read("war3map.w3u")?).map_err(to_io)?;
    let abilities = crate::objects::parse_w3a(&read("war3map.w3a")?).map_err(to_io)?;
    let wts = crate::upgrades::parse_wts(&crate::unpack::load_wts(unpack)?);
    let tables = ObjectTables {
        units: &units,
        abilities: &abilities,
        wts: &wts,
    };
    let paths = collect_sources(root)?;
    let mut sources = Vec::with_capacity(paths.len());
    for path in paths {
        if path.file_name().is_some_and(|name| name == "rust_cites.rs") {
            continue;
        }
        let text = fs::read_to_string(&path)
            .map_err(|err| io::Error::new(err.kind(), format!("{}: {err}", path.display())))?;
        sources.push((path.to_string_lossy().replace('\\', "/"), text));
    }
    let mut report = audit_object_sources(&sources, &tables);
    report.unit_entries = tables.units.entries.len();
    report.ability_entries = tables.abilities.entries.len();
    Ok(report)
}

/// Verify the given in-memory sources against decoded object tables (used by the tests).
pub fn audit_object_sources(
    sources: &[(String, String)],
    tables: &ObjectTables<'_>,
) -> ObjectCiteReport {
    let mut report = ObjectCiteReport {
        files_scanned: sources.len(),
        unit_entries: tables.units.entries.len(),
        ability_entries: tables.abilities.entries.len(),
        counts: ObjectCounts::default(),
        files: Vec::new(),
        failures: Vec::new(),
    };

    for (file, text) in sources {
        let mut counts = ObjectCounts::default();
        for segment in segments(text) {
            for citation in parse_object_citations(&segment, file) {
                counts.total += 1;
                if citation.prose {
                    counts.prose += 1;
                }
                match citation.object_file {
                    ObjectFile::W3u => counts.w3u += 1,
                    ObjectFile::W3a => counts.w3a += 1,
                }
                match verify_object_citation(&citation, tables) {
                    Ok(()) => counts.verified += 1,
                    Err((kind, actual)) => {
                        counts.record_failure(kind);
                        report.failures.push(ObjectFailure {
                            file: citation.file.clone(),
                            file_line: citation.file_line,
                            origin: citation.origin,
                            object_file: citation.object_file,
                            raw: citation.raw.clone(),
                            field: citation.field.clone(),
                            claimed: citation.claimed.clone(),
                            reason: kind,
                            actual,
                            prose: citation.prose,
                        });
                    }
                }
            }
        }
        report.counts.total += counts.total;
        report.counts.w3u += counts.w3u;
        report.counts.w3a += counts.w3a;
        report.counts.prose += counts.prose;
        report.counts.not_a_string += counts.not_a_string;
        report.counts.verified += counts.verified;
        report.counts.malformed += counts.malformed;
        report.counts.unknown_object += counts.unknown_object;
        report.counts.missing_field += counts.missing_field;
        report.counts.value_mismatch += counts.value_mismatch;
        report.counts.undecoded += counts.undecoded;
        report.files.push(ObjectFileReport {
            file: file.clone(),
            counts,
        });
    }
    report
}

fn parse_object_citations(segment: &Segment, file: &str) -> Vec<ObjectCitation> {
    // A citation must begin the comment: `// w3u H0AZ ugol=500`. Prose that merely mentions a
    // `w3u` field (the catalog's reason strings do) is not a citation and is never scanned.
    if segment.origin != Origin::Comment {
        return Vec::new();
    }
    let text = segment
        .text
        .trim_start()
        .trim_start_matches(['!', '/'])
        .trim_start();
    if !(text.starts_with("w3u ")
        || text.starts_with("w3a ")
        || text.starts_with("w3u-prose ")
        || text.starts_with("w3a-prose "))
    {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        // Compare bytes, not a string slice: `i` walks every byte and may land inside a UTF-8
        // character in a Korean comment. The `-prose` tags are tried first.
        let (object_file, prose, tag_len) = if bytes[i..].starts_with(b"w3u-prose") {
            (ObjectFile::W3u, true, 9)
        } else if bytes[i..].starts_with(b"w3a-prose") {
            (ObjectFile::W3a, true, 9)
        } else if bytes[i..].starts_with(b"w3u") {
            (ObjectFile::W3u, false, 3)
        } else if bytes[i..].starts_with(b"w3a") {
            (ObjectFile::W3a, false, 3)
        } else {
            i += 1;
            continue;
        };
        let bounded_left = i == 0 || !is_reference_byte(bytes[i - 1]);
        let bounded_right = bytes
            .get(i + tag_len)
            .is_some_and(|byte| byte.is_ascii_whitespace());
        if !bounded_left || !bounded_right {
            i += 1;
            continue;
        }
        let rest = text[i + tag_len..].trim_start();
        let Some((raw, after_raw)) = split_word(rest) else {
            i += tag_len;
            continue;
        };
        if raw.len() != 4 || !raw.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            i += tag_len;
            continue;
        }
        let after_raw = after_raw.trim_start();
        let Some((field, after_field)) = split_field(after_raw) else {
            i += tag_len;
            continue;
        };
        let (field, value) = if prose {
            let after = after_field.trim_start();
            match after
                .strip_prefix("contains")
                .and_then(|rest| rest.trim_start().strip_prefix('"'))
            {
                Some(rest) => match rest.find('"') {
                    Some(close) => (field, &rest[..close]),
                    None => (field, ""),
                },
                None => (field, ""),
            }
        } else {
            let claim_text = after_field
                .strip_prefix('=')
                .map(str::trim_start)
                .unwrap_or("");
            split_field_and_claim(field, claim_text).unwrap_or((field, ""))
        };
        out.push(ObjectCitation {
            file: file.to_owned(),
            file_line: segment.line,
            origin: segment.origin,
            object_file,
            raw: raw.to_owned(),
            field: field.to_owned(),
            claimed: value.to_owned(),
            prose,
        });
        i += tag_len;
    }
    out
}

fn split_word(text: &str) -> Option<(&str, &str)> {
    let end = text
        .bytes()
        .position(|byte| byte.is_ascii_whitespace() || byte == b'=')
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    Some((&text[..end], &text[end..]))
}

/// Split a field id (`ugol`, `acdn@1`) from the text after it. Returns `None` when the id is
/// empty or contains a character the object files never use.
fn split_field(text: &str) -> Option<(&str, &str)> {
    let end = text
        .bytes()
        .position(|byte| !(byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'@')))
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    Some((&text[..end], &text[end..]))
}

fn split_field_and_claim<'a>(field: &'a str, after_eq: &'a str) -> Option<(&'a str, &'a str)> {
    if after_eq.is_empty() {
        return None;
    }
    if let Some(rest) = after_eq.strip_prefix('"') {
        let close = rest.find('"')?;
        return Some((field, &after_eq[..close + 2]));
    }
    let end = after_eq
        .bytes()
        .position(|byte| byte.is_ascii_whitespace() || byte == b'`')
        .unwrap_or(after_eq.len());
    if end == 0 {
        return None;
    }
    Some((field, &after_eq[..end]))
}

fn verify_object_citation(
    citation: &ObjectCitation,
    tables: &ObjectTables<'_>,
) -> Result<(), (ObjectFailureKind, Option<String>)> {
    let table = match citation.object_file {
        ObjectFile::W3u => tables.units,
        ObjectFile::W3a => tables.abilities,
    };
    let Some(entry) = table.get(&citation.raw) else {
        return Err((ObjectFailureKind::UnknownObject, None));
    };
    let Some(value) = entry.fields.get(&citation.field) else {
        return Err((ObjectFailureKind::MissingField, None));
    };
    let actual = describe_object_value(value);
    if citation.prose {
        let ObjectValue::String(text) = value else {
            return Err((ObjectFailureKind::NotAString, Some(actual)));
        };
        if citation.claimed.is_empty() {
            return Err((ObjectFailureKind::Malformed, Some(actual)));
        }
        let resolved = match text.strip_prefix("TRIGSTR_") {
            Some(number) => number
                .parse::<u32>()
                .ok()
                .and_then(|key| tables.wts.get(&key))
                .map_or(text.as_str(), String::as_str),
            None => text.as_str(),
        };
        return if resolved.contains(&citation.claimed) {
            Ok(())
        } else {
            Err((ObjectFailureKind::ValueMismatch, Some(actual)))
        };
    }
    let Some(claim) = Claim::parse(&citation.claimed) else {
        return Err((ObjectFailureKind::Malformed, Some(actual)));
    };
    if claim.matches(value) {
        Ok(())
    } else {
        Err((ObjectFailureKind::ValueMismatch, Some(actual)))
    }
}

fn describe_object_value(value: &ObjectValue) -> String {
    match value {
        ObjectValue::Int(value) => value.to_string(),
        ObjectValue::Real(value) | ObjectValue::Unreal(value) => format!("{value:?}"),
        ObjectValue::String(value) => format!("{value:?}"),
        ObjectValue::Bool(value) => value.to_string(),
        ObjectValue::Char(value) => format!("{value:?}"),
        ObjectValue::Unresolved { code, .. } => format!("<unresolved type {code:#x}>"),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Claim {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Char(char),
}

impl Claim {
    fn parse(text: &str) -> Option<Self> {
        if let Some(hex) = text.strip_prefix('$') {
            return i64::from_str_radix(hex, 16).ok().map(Self::Int);
        }
        if let Some(rest) = text.strip_prefix('"') {
            let close = rest.find('"')?;
            return Some(Self::Str(rest[..close].to_owned()));
        }
        match text {
            "true" => return Some(Self::Bool(true)),
            "false" => return Some(Self::Bool(false)),
            _ => {}
        }
        if let Ok(value) = text.parse::<i64>() {
            return Some(Self::Int(value));
        }
        if let Ok(value) = text.parse::<f64>() {
            return Some(Self::Float(value));
        }
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(ch), None) => Some(Self::Char(ch)),
            _ => None,
        }
    }

    fn matches(&self, value: &ObjectValue) -> bool {
        match (self, value) {
            (Self::Int(claim), ObjectValue::Int(actual)) => *claim == i64::from(*actual),
            (Self::Float(claim), ObjectValue::Real(actual))
            | (Self::Float(claim), ObjectValue::Unreal(actual)) => {
                (*claim as f32).to_bits() == actual.to_bits()
            }
            (Self::Int(claim), ObjectValue::Real(actual))
            | (Self::Int(claim), ObjectValue::Unreal(actual)) => {
                (*claim as f32).to_bits() == actual.to_bits()
            }
            (Self::Str(claim), ObjectValue::String(actual)) => claim == actual,
            (Self::Bool(claim), ObjectValue::Bool(actual)) => claim == actual,
            (Self::Char(claim), ObjectValue::Char(actual)) => claim == actual,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "\
function Mto takes integer gto,integer Zto returns integer
local integer uto=ERo(gto,Zto)
set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
if Dk>Mxo then
endfunction
set Gv=32";

    fn audit(source: &str) -> RustCiteReport {
        audit_sources(
            &[("src/demo.rs".to_owned(), source.to_owned())],
            SCRIPT,
            RECOVERED_SCRIPT.to_owned(),
        )
    }

    #[test]
    fn bare_citation_verifies_without_a_snippet() {
        let report = audit("// the roll lives at :3\n");
        assert_eq!(report.counts.total, 1);
        assert_eq!(report.counts.verified, 1);
        assert_eq!(report.counts.no_snippet, 1);
        assert!(report.is_clean());
    }

    #[test]
    fn a_quoted_snippet_must_sit_on_the_cited_line() {
        let good = audit("// :3 `set OI=ModuloInteger($10dcd*OI+1,$7fffffff)`\n");
        assert_eq!(good.counts.snippet_backed(), 1);
        assert!(good.is_clean());

        let wrong = audit("// :3 `set Gv=32`\n");
        assert_eq!(wrong.failures.len(), 1);
        assert_eq!(wrong.failures[0].reason, FailureKind::SnippetMismatch);
        assert_eq!(wrong.failures[0].found_at, vec![6]);
    }

    #[test]
    fn a_bare_token_followed_by_punctuation_has_no_snippet() {
        // `:3), consumed by` is prose, not a quote: do not invent a snippet from it.
        let report = audit("// (`war3map-recovered.j` :3), consumed by the loop\n");
        assert_eq!(report.counts.no_snippet, 1);
        assert!(report.is_clean());
    }

    #[test]
    fn a_wrapped_token_can_carry_a_snippet_span() {
        let report = audit("// :1-:2 (`:3` `set OI=ModuloInteger`)\n");
        assert_eq!(report.counts.snippet_backed(), 1);
        assert!(report.is_clean());
    }

    #[test]
    fn a_span_tail_is_read_as_the_quote() {
        let report = audit("// `:4 if Dk>Mxo then`\n");
        assert_eq!(report.counts.snippet_backed(), 1);
        assert!(report.is_clean());
    }

    #[test]
    fn a_quote_line_reading_is_checked_verbatim() {
        let good = audit("//! ```text\n//! :2 local integer uto=ERo(gto,Zto)\n//! ```\n");
        assert_eq!(good.counts.snippet_backed(), 1);
        assert!(good.is_clean());

        let bad = audit("//! ```text\n//! :2 local integer uto=ERO(gto,Zto)\n//! ```\n");
        assert_eq!(bad.failures[0].reason, FailureKind::SnippetMismatch);
    }

    #[test]
    fn prose_after_a_citation_is_not_a_quote() {
        let report = audit("// :2 the function below is the shared stream\n");
        assert_eq!(report.counts.no_snippet, 1);
        assert!(report.is_clean());
    }

    #[test]
    fn a_source_name_span_is_not_a_snippet() {
        let report = audit("// handler (:3 `war3map-recovered.j`) prints\n");
        assert_eq!(report.counts.no_snippet, 1);
        assert!(report.is_clean());
    }

    #[test]
    fn ranges_are_ordered_and_bounded() {
        let report =
            audit("// :2-:5 covers the function\n// :5-:2 is backwards\n// :5-:99 runs off\n");
        assert_eq!(report.counts.ranges, 3);
        assert_eq!(report.counts.out_of_range, 2);
        assert_eq!(report.counts.verified, 1);
        let reasons: Vec<_> = report.failures.iter().map(|f| f.reason).collect();
        assert_eq!(
            reasons,
            vec![FailureKind::RangeInverted, FailureKind::OutOfRange]
        );
    }

    #[test]
    fn line_zero_and_past_the_end_fail() {
        let report = audit("// :0 nothing\n// :9000 nothing\n");
        assert_eq!(report.counts.out_of_range, 2);
        assert!(report
            .failures
            .iter()
            .all(|f| f.reason == FailureKind::OutOfRange));
    }

    #[test]
    fn another_map_is_flagged() {
        let report = audit("// war3map.w3u:2 is data, not a script line\n");
        assert_eq!(report.counts.foreign_map, 1);
        assert_eq!(report.failures[0].reason, FailureKind::ForeignMap);
        let explicit = audit("// :3 `war3map.wts`\n");
        assert_eq!(explicit.counts.foreign_map, 1);
    }

    #[test]
    fn python_references_are_ignored() {
        let report = audit("// ported from env.py:345 and navi:UPo:1\n");
        assert_eq!(report.counts.total, 0);
        assert_eq!(report.ignored_non_map, 2);
        assert!(report.is_clean());
    }

    #[test]
    fn string_literals_are_scanned_too() {
        let report = audit("const SITE: &str = \":3\";\n");
        assert_eq!(report.counts.total, 1);
        assert_eq!(report.counts.verified, 1);
    }

    #[test]
    fn a_line_comment_inside_a_string_is_not_a_comment() {
        let report = audit("const URL: &str = \"https://example.com/:3\";\n");
        assert_eq!(report.counts.total, 1);
        assert_eq!(report.failures.len(), 0);
        assert_eq!(report.counts.no_snippet, 1);
    }

    #[test]
    fn the_line_number_is_the_line_inside_the_file() {
        let report = audit("// header\n\n// :3 `set OI=ModuloInteger`\n");
        assert_eq!(report.failures.len(), 0);
        assert_eq!(report.files[0].counts.total, 1);
    }

    // ---- object-data citations -------------------------------------------------------------

    #[allow(clippy::type_complexity)]
    fn object_table(rows: &[(&str, &str, &[(&str, ObjectValue)])]) -> ObjectTable {
        ObjectTable {
            entries: rows
                .iter()
                .map(|(original, new_id, fields)| crate::objects::ObjectEntry {
                    original: (*original).to_owned(),
                    new_id: (*new_id).to_owned(),
                    modified: original != new_id,
                    fields: fields
                        .iter()
                        .map(|(field, value)| ((*field).to_owned(), value.clone()))
                        .collect(),
                })
                .collect(),
        }
    }

    fn audit_objects(source: &str) -> ObjectCiteReport {
        let units = object_table(&[(
            "hfoo",
            "H0AZ",
            &[
                ("ugol", ObjectValue::Int(500)),
                ("usma", ObjectValue::Int(7)),
                ("usrg", ObjectValue::Int(9)),
            ],
        )]);
        let abilities = object_table(&[
            ("AHpx", "A0BV", &[("acdn@1", ObjectValue::Real(0.2))]),
            (
                "Aimp",
                "A0D0",
                &[
                    (
                        "aub1@1",
                        ObjectValue::String(
                            "공격시 10% 확률 / 자신 주변 650 / 40만 마법데미지".to_owned(),
                        ),
                    ),
                    ("acdn@1", ObjectValue::Real(0.2)),
                ],
            ),
        ]);
        audit_object_sources(
            &[("src/demo.rs".to_owned(), source.to_owned())],
            &ObjectTables {
                units: &units,
                abilities: &abilities,
                wts: &std::collections::BTreeMap::new(),
            },
        )
    }

    #[test]
    fn an_object_field_value_verifies() {
        let report = audit_objects("// w3u H0AZ ugol=500 w3u H0AZ usma=7 w3u H0AZ usrg=9\n");
        assert_eq!(report.counts.total, 3);
        assert_eq!(report.counts.verified, 3);
        assert!(report.is_clean());

        let hex = audit_objects("// w3u H0AZ ugol=$1f4\n");
        assert_eq!(hex.counts.verified, 1);
    }

    #[test]
    fn an_object_value_mismatch_reports_the_actual_value() {
        let report = audit_objects("// w3u H0AZ usma=8\n");
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.failures[0].reason, ObjectFailureKind::ValueMismatch);
        assert_eq!(report.failures[0].actual.as_deref(), Some("7"));
    }

    #[test]
    fn an_unknown_object_or_field_fails() {
        let unknown = audit_objects("// w3u nope ugol=500\n");
        assert_eq!(unknown.failures[0].reason, ObjectFailureKind::UnknownObject);
        let missing = audit_objects("// w3u H0AZ ufoo=1\n");
        assert_eq!(missing.failures[0].reason, ObjectFailureKind::MissingField);
    }

    #[test]
    fn a_leveled_w3a_real_field_verifies() {
        let report = audit_objects("// w3a A0BV acdn@1=0.2\n");
        assert_eq!(report.counts.w3a, 1);
        assert_eq!(report.counts.verified, 1);
        let wrong = audit_objects("// w3a A0BV acdn@1=0.5\n");
        assert_eq!(wrong.failures[0].reason, ObjectFailureKind::ValueMismatch);
    }

    #[test]
    fn a_citation_without_a_value_is_malformed() {
        let report = audit_objects("// w3u H0AZ ugol\n");
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.failures[0].reason, ObjectFailureKind::Malformed);
    }

    #[test]
    fn korean_text_after_a_citation_does_not_split_a_character() {
        let report = audit_objects("// w3u H0AZ ugol=500 조합\n");
        assert_eq!(report.counts.total, 1);
        assert_eq!(report.counts.verified, 1);
    }

    #[test]
    fn prose_that_mentions_a_w3u_field_is_not_a_citation() {
        let report = audit_objects("/// the w3u h0AX ugol 100 entry\n");
        assert_eq!(report.counts.total, 0);
        assert!(report.is_clean());
    }

    #[test]
    fn a_prose_substring_verifies() {
        let report = audit_objects(
            "// w3a-prose A0D0 aub1@1 contains \"10%\"\n// w3a-prose A0D0 aub1@1 contains \"650\"\n",
        );
        assert_eq!(report.counts.total, 2);
        assert_eq!(report.counts.prose, 2);
        assert_eq!(report.counts.verified, 2);
        assert!(report.is_clean());
    }

    #[test]
    fn a_prose_substring_that_is_absent_fails() {
        let report = audit_objects("// w3a-prose A0D0 aub1@1 contains \"11%\"\n");
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.failures[0].reason, ObjectFailureKind::ValueMismatch);
        assert!(report.failures[0].prose);
    }

    #[test]
    fn a_prose_field_that_is_not_a_string_fails() {
        let report = audit_objects("// w3a-prose A0D0 acdn@1 contains \"0\"\n");
        assert_eq!(report.failures[0].reason, ObjectFailureKind::NotAString);
    }

    #[test]
    fn a_prose_citation_without_a_substring_is_malformed() {
        let report = audit_objects("// w3a-prose A0D0 aub1@1\n");
        assert_eq!(report.failures[0].reason, ObjectFailureKind::Malformed);
    }

    #[test]
    fn a_prose_trigstr_resolves_through_the_wts() {
        let units = object_table(&[]);
        let abilities = object_table(&[(
            "Aimp",
            "A0D0",
            &[("aub1@1", ObjectValue::String("TRIGSTR_5168".to_owned()))],
        )]);
        let mut wts = std::collections::BTreeMap::new();
        wts.insert(
            5168,
            "공격시 10% 확률 / 자신 주변 650 / 40만 마법데미지".to_owned(),
        );
        let report = audit_object_sources(
            &[(
                "src/demo.rs".to_owned(),
                "// w3a-prose A0D0 aub1@1 contains \"650\"\n".to_owned(),
            )],
            &ObjectTables {
                units: &units,
                abilities: &abilities,
                wts: &wts,
            },
        );
        assert_eq!(report.counts.verified, 1);
        assert!(report.is_clean());
    }

    #[test]
    fn no_object_citations_is_a_clean_report() {
        let report = audit_objects("/// just docs\n");
        assert_eq!(report.counts.total, 0);
        assert!(report.is_clean());
    }
}
