//! `audit`, `audit-rust-cites`, `audit-rust-object-cites`: re-check the citations the map rules and
//! the Rust sources carry.

use std::error::Error;
use std::path::Path;

use or_ordr_core::audit::audit_rules;
use or_ordr_core::cite::{Cite, CitedRule};

pub(crate) fn default_rules() -> Vec<CitedRule> {
    const SOURCE: &str = "war3map-recovered.j";
    vec![
        CitedRule::new(
            "The shared OI stream steps OI = ModuloInteger($10dcd*OI+1,$7fffffff) at :4117.",
            vec![Cite::new(
                SOURCE,
                4117,
                "set OI=ModuloInteger($10dcd*OI+1,$7fffffff)",
            )],
        ),
        CitedRule::new(
            "Mto(lo,hi) is defined by the map itself at :4111-:4119.",
            vec![Cite::new(
                SOURCE,
                4111,
                "function Mto takes integer gto,integer Zto returns integer",
            )],
        ),
    ]
}

pub(crate) fn run_audit(script_path: &Path, rules_path: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let script = std::fs::read_to_string(script_path)?;
    let rules = match rules_path {
        Some(path) => {
            let text = std::fs::read_to_string(path)?;
            serde_json::from_str::<Vec<CitedRule>>(&text)?
        }
        None => default_rules(),
    };
    let report = audit_rules(&rules, &script);
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report.is_clean() {
        Ok(())
    } else {
        Err(format!("{} citation failure(s)", report.failures()).into())
    }
}

/// Audit the map citations the Rust sources carry in their own comments and prose.
///
/// `Audit` re-reads the citations lifted from the Python rule tables; this re-reads the lines the
/// Rust port itself cites. The pass is read-only and no test depends on it, so a file another
/// lane is still writing can only make the numbers stale, never break the build.
pub(crate) fn run_rust_cites(
    script: &Path,
    root: &Path,
    json_out: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    use or_ordr_core::rust_cites::audit_tree;
    use std::time::Instant;

    let started = Instant::now();
    let text = std::fs::read_to_string(script)?;
    let report = audit_tree(root, &script.display().to_string(), &text)?;
    let elapsed_ms = started.elapsed().as_millis();
    print_rust_cites(&report, elapsed_ms);
    if let Some(path) = json_out {
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&rust_cites_json(&report, elapsed_ms))?,
        )?;
        println!("wrote JSON report to {}", path.display());
    }
    if report.is_clean() {
        Ok(())
    } else {
        Err(format!(
            "{} citation failure(s): {} out-of-range, {} snippet-mismatch, {} foreign-map",
            report.failures.len(),
            report.counts.out_of_range,
            report.counts.snippet_mismatch,
            report.counts.foreign_map
        )
        .into())
    }
}

/// Audit `w3u`/`w3a` field citations (`w3u RAW field=value`) against the unpacked object files.
///
/// The object files are binary tables, so a field citation replaces a text line citation for the
/// rules the map stores in `war3map.w3u` / `war3map.w3a` (prices, stock, cooldowns). Zero citations
/// is a clean report: the verifier is ready before the handler lane inserts the lines.
pub(crate) fn run_rust_object_cites(
    root: &Path,
    unpack: &Path,
    json_out: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    use or_ordr_core::rust_cites::audit_object_tree;
    use std::time::Instant;

    let started = Instant::now();
    let report = audit_object_tree(root, unpack)?;
    let elapsed_ms = started.elapsed().as_millis();
    print_object_cites(&report, elapsed_ms);
    if let Some(path) = json_out {
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&object_cites_json(&report, elapsed_ms))?,
        )?;
        println!("wrote JSON report to {}", path.display());
    }
    if report.is_clean() {
        Ok(())
    } else {
        Err(format!("{} object citation failure(s)", report.failures.len()).into())
    }
}

pub(crate) fn print_object_cites(report: &or_ordr_core::rust_cites::ObjectCiteReport, elapsed_ms: u128) {
    let counts = &report.counts;
    println!("Rust object-data citation audit");
    println!(
        "  entries       w3u {} / w3a {}",
        report.unit_entries, report.ability_entries
    );
    println!("  files scanned {}", report.files_scanned);
    println!(
        "  citations     {} total (w3u {}, w3a {}, prose {})",
        counts.total, counts.w3u, counts.w3a, counts.prose
    );
    println!(
        "  verified      {}   failed {} ({} malformed, {} unknown-object, {} missing-field, {} value-mismatch)",
        counts.verified,
        counts.total - counts.verified,
        counts.malformed,
        counts.unknown_object,
        counts.missing_field,
        counts.value_mismatch
    );
    println!();

    let width = report
        .files
        .iter()
        .map(|file| file.file.len())
        .chain(std::iter::once("file".len()))
        .max()
        .unwrap_or(4);
    println!(
        "{:<width$}  {:>6}  {:>6}  {:>4}  {:>4}  {:>10}  {:>6}  {:>7}",
        "file", "total", "verify", "w3u", "w3a", "malformed", "unk", "missing"
    );
    for file in &report.files {
        let counts = &file.counts;
        println!(
            "{:<width$}  {:>6}  {:>6}  {:>4}  {:>4}  {:>10}  {:>6}  {:>7}",
            file.file,
            counts.total,
            counts.verified,
            counts.w3u,
            counts.w3a,
            counts.malformed,
            counts.unknown_object,
            counts.missing_field
        );
    }

    println!();
    if report.failures.is_empty() {
        println!("failures: none");
    } else {
        println!("failures ({}):", report.failures.len());
        for failure in &report.failures {
            println!(
                "  {}:{} [{}] -> {}{} {} {}= {} -> {}",
                failure.file,
                failure.file_line,
                failure.origin.as_str(),
                failure.object_file.as_str(),
                if failure.prose { "-prose" } else { "" },
                failure.raw,
                failure.field,
                failure.claimed,
                failure.reason.as_str()
            );
            if let Some(actual) = &failure.actual {
                println!("      object file holds: {actual}");
            }
        }
    }

    println!();
    if report.is_clean() {
        println!(
            "OK: {} object citation(s) verified in {elapsed_ms} ms",
            counts.total
        );
    } else {
        println!(
            "FAIL: {} of {} object citation(s) failed in {elapsed_ms} ms",
            counts.total - counts.verified,
            counts.total
        );
    }
}

pub(crate) fn object_cites_json(
    report: &or_ordr_core::rust_cites::ObjectCiteReport,
    elapsed_ms: u128,
) -> serde_json::Value {
    let files: Vec<serde_json::Value> = report
        .files
        .iter()
        .map(|file| {
            let counts = &file.counts;
            serde_json::json!({
                "file": file.file,
                "counts": {
                    "total": counts.total,
                    "w3u": counts.w3u,
                    "w3a": counts.w3a,
                    "prose": counts.prose,
                    "verified": counts.verified,
                    "malformed": counts.malformed,
                    "unknown_object": counts.unknown_object,
                    "missing_field": counts.missing_field,
                    "value_mismatch": counts.value_mismatch,
                    "undecoded": counts.undecoded,
                    "not_a_string": counts.not_a_string,
                },
            })
        })
        .collect();
    let failures: Vec<serde_json::Value> = report
        .failures
        .iter()
        .map(|failure| {
            serde_json::json!({
                "file": failure.file,
                "file_line": failure.file_line,
                "origin": failure.origin.as_str(),
                "object_file": failure.object_file.as_str(),
                "prose": failure.prose,
                "raw": failure.raw,
                "field": failure.field,
                "claimed": failure.claimed,
                "reason": failure.reason.as_str(),
                "actual": failure.actual,
            })
        })
        .collect();
    let counts = &report.counts;
    serde_json::json!({
        "files_scanned": report.files_scanned,
        "unit_entries": report.unit_entries,
        "ability_entries": report.ability_entries,
        "scan_ms": elapsed_ms,
        "counts": {
            "total": counts.total,
            "w3u": counts.w3u,
            "w3a": counts.w3a,
            "prose": counts.prose,
            "verified": counts.verified,
            "malformed": counts.malformed,
            "unknown_object": counts.unknown_object,
            "missing_field": counts.missing_field,
            "value_mismatch": counts.value_mismatch,
            "undecoded": counts.undecoded,
            "not_a_string": counts.not_a_string,
        },
        "files": files,
        "failures": failures,
    })
}

pub(crate) fn cited_label(start: u32, end: Option<u32>) -> String {
    match end {
        Some(end) => format!(":{start}-:{end}"),
        None => format!(":{start}"),
    }
}

pub(crate) fn print_rust_cites(report: &or_ordr_core::rust_cites::RustCiteReport, elapsed_ms: u128) {
    use or_ordr_core::rust_cites::FailureKind;

    let counts = &report.counts;
    println!("Rust source citation audit");
    println!(
        "  script        {} ({} lines)",
        report.script, report.script_lines
    );
    println!("  files scanned {}", report.files_scanned);
    println!(
        "  citations     {} total, {} snippet-backed, {} bare, {} ranges",
        counts.total,
        counts.snippet_backed(),
        counts.no_snippet,
        counts.ranges
    );
    println!(
        "  verified      {}   failed {} ({} out-of-range, {} snippet-mismatch, {} foreign-map)",
        counts.verified,
        counts.total - counts.verified,
        counts.out_of_range,
        counts.snippet_mismatch,
        counts.foreign_map
    );
    println!(
        "  ignored       {} non-map references",
        report.ignored_non_map
    );
    println!("  a bare citation proves only that the line exists, not what it says");
    println!();

    let width = report
        .files
        .iter()
        .map(|file| file.file.len())
        .chain(std::iter::once("file".len()))
        .max()
        .unwrap_or(4);
    println!(
        "{:<width$}  {:>6}  {:>6}  {:>6}  {:>5}  {:>6}  {:>10}  {:>7}",
        "file", "total", "verify", "bare", "range", "oor", "snip-miss", "foreign"
    );
    for file in &report.files {
        let counts = &file.counts;
        println!(
            "{:<width$}  {:>6}  {:>6}  {:>6}  {:>5}  {:>6}  {:>10}  {:>7}",
            file.file,
            counts.total,
            counts.verified,
            counts.no_snippet,
            counts.ranges,
            counts.out_of_range,
            counts.snippet_mismatch,
            counts.foreign_map
        );
    }

    println!();
    if report.failures.is_empty() {
        println!("failures: none");
    } else {
        println!("failures ({}):", report.failures.len());
        for failure in &report.failures {
            println!(
                "  {}:{} [{}] -> {} -> {}",
                failure.file,
                failure.file_line,
                failure.origin.as_str(),
                cited_label(failure.cited_line, failure.cited_end),
                failure.reason.as_str()
            );
            if let Some(snippet) = &failure.snippet {
                println!("      quoted: {snippet:?}");
            }
            if let Some(actual) = &failure.actual {
                println!("      line:   {actual:?}");
            }
            if !failure.found_at.is_empty() {
                let places: Vec<String> = failure
                    .found_at
                    .iter()
                    .map(|line| format!(":{line}"))
                    .collect();
                println!("      snippet occurs at {} - wrong line", places.join(", "));
            } else if failure.reason == FailureKind::SnippetMismatch {
                println!("      snippet occurs nowhere in the script (paraphrased or invented)");
            }
        }
    }

    println!();
    if report.is_clean() {
        println!(
            "OK: {} citation(s) verified in {elapsed_ms} ms",
            counts.total
        );
    } else {
        println!(
            "FAIL: {} of {} citation(s) failed in {elapsed_ms} ms",
            counts.total - counts.verified,
            counts.total
        );
    }
}

pub(crate) fn counts_json(counts: &or_ordr_core::rust_cites::Counts) -> serde_json::Value {
    serde_json::json!({
        "total": counts.total,
        "verified": counts.verified,
        "snippet_backed": counts.snippet_backed(),
        "no_snippet": counts.no_snippet,
        "ranges": counts.ranges,
        "out_of_range": counts.out_of_range,
        "snippet_mismatch": counts.snippet_mismatch,
        "foreign_map": counts.foreign_map,
    })
}

pub(crate) fn rust_cites_json(
    report: &or_ordr_core::rust_cites::RustCiteReport,
    elapsed_ms: u128,
) -> serde_json::Value {
    let files: Vec<serde_json::Value> = report
        .files
        .iter()
        .map(|file| {
            serde_json::json!({
                "file": file.file,
                "counts": counts_json(&file.counts),
            })
        })
        .collect();
    let failures: Vec<serde_json::Value> = report
        .failures
        .iter()
        .map(|failure| {
            serde_json::json!({
                "file": failure.file,
                "file_line": failure.file_line,
                "origin": failure.origin.as_str(),
                "cited_line": failure.cited_line,
                "cited_end": failure.cited_end,
                "snippet": failure.snippet,
                "reason": failure.reason.as_str(),
                "snippet_found_at": failure.found_at,
                "actual": failure.actual,
            })
        })
        .collect();
    serde_json::json!({
        "script": report.script,
        "script_lines": report.script_lines,
        "files_scanned": report.files_scanned,
        "scan_ms": elapsed_ms,
        "counts": counts_json(&report.counts),
        "ignored_non_map": report.ignored_non_map,
        "files": files,
        "failures": failures,
    })
}
