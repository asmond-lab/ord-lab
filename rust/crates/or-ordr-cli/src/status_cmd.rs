//! `status`: the scoreboard. Reads every eval log, verifies it, and reports where the curriculum
//! stands.

use std::error::Error;
use std::path::{Path, PathBuf};

pub(crate) fn glob_match(pattern: &str, name: &str) -> bool {
    fn go(pattern: &[char], name: &[char]) -> bool {
        match pattern.first() {
            None => name.is_empty(),
            Some('*') => go(&pattern[1..], name) || (!name.is_empty() && go(pattern, &name[1..])),
            Some('?') => !name.is_empty() && go(&pattern[1..], &name[1..]),
            Some(ch) => name.first() == Some(ch) && go(&pattern[1..], &name[1..]),
        }
    }
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    go(&pattern, &name)
}

pub(crate) fn expand_logs(path: &Path) -> Vec<PathBuf> {
    let text = path.to_string_lossy();
    let mut out = Vec::new();
    if text.contains('*') || text.contains('?') {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let pattern = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if glob_match(&pattern, &name) && entry.path().is_file() {
                    out.push(entry.path());
                }
            }
        }
    } else if path.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let candidate = entry.path();
                if candidate.is_file()
                    && candidate
                        .extension()
                        .is_some_and(|extension| extension == "jsonl")
                {
                    out.push(candidate);
                }
            }
        }
    } else if path.is_file() {
        out.push(path.to_path_buf());
    }
    out.sort();
    out
}

pub(crate) fn short_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_owned())
}

pub(crate) fn ladder_label(id: u8) -> &'static str {
    match id {
        1 => "쉬움",
        2 => "보통",
        3 => "어려움",
        4 => "지옥",
        5 => "신(이세계)",
        _ => "악몽(이세계)",
    }
}

/// `status --logs <glob-or-dir>`: verify every log, print the ladder scoreboard, gate the exit.
pub(crate) fn run_status(logs: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let default = Path::new("logs");
    let root = logs.unwrap_or_else(|| {
        if default.is_dir() {
            default
        } else {
            Path::new(".")
        }
    });
    let files = expand_logs(root);
    let mut inputs = Vec::with_capacity(files.len());
    for file in &files {
        let lines: Vec<String> = std::fs::read_to_string(file)?
            .lines()
            .map(str::to_owned)
            .collect();
        inputs.push((file.to_string_lossy().to_string(), lines));
    }
    let report = or_ordr_learn::status_from_logs(&inputs);

    println!(
        "{:<12} {:<30} {:>8} {:>10} {:>8} {:>9}  verdict",
        "difficulty", "log", "episodes", "ucz_clears", "ucz_rate", "threshold"
    );
    for row in &report.rows {
        let (log, episodes, clears, rate) = match &row.log {
            Some(log) => (
                short_name(&log.file),
                log.episodes.to_string(),
                log.clears.to_string(),
                format!("{:.4}", log.clear_rate),
            ),
            None => (
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
            ),
        };
        let verdict = match row.verdict {
            or_ordr_learn::StatusVerdict::Pass => "PASS".to_owned(),
            or_ordr_learn::StatusVerdict::Fail => "FAIL".to_owned(),
            or_ordr_learn::StatusVerdict::Blocked => match (row.blocked_by, row.rejected.first()) {
                (Some(prior), _) => format!("BLOCKED ({} not passed)", ladder_label(prior)),
                (None, Some((file, reason))) => {
                    format!("BLOCKED (rejected {}: {})", short_name(file), reason)
                }
                (None, None) => "BLOCKED (no verified log)".to_owned(),
            },
        };
        println!(
            "{:<12} {:<30} {:>8} {:>10} {:>8} {:>9.2}  {}",
            row.label, log, episodes, clears, rate, row.threshold, verdict
        );
    }
    for row in &report.rows {
        for (file, reason) in &row.rejected {
            println!("REJECTED {}: {}", short_name(file), reason);
        }
    }
    for (file, reason) in &report.rejected_files {
        println!("REJECTED {}: {}", short_name(file), reason);
    }
    match &report.best {
        Some(best) => println!(
            "best log: {} | census {:?} | golden {} | created_unix_s {}",
            short_name(&best.file),
            best.catalog_census,
            best.golden_sha256,
            best.created_unix_s
        ),
        None => println!("best log: none"),
    }
    // The census is a property of the catalog, not of any log, so it is printed whether or not a
    // usable log exists. The handoff contract reports it at every step.
    {
        let families = or_ordr_core::audit::catalog();
        let count = |fidelity| {
            families
                .iter()
                .filter(|family| family.fidelity == fidelity)
                .count()
        };
        println!(
            "census [full, partial, engine-approx, alias] = [{}, {}, {}, {}] of {} families",
            count(or_ordr_core::audit::Fidelity::Full),
            count(or_ordr_core::audit::Fidelity::Partial),
            count(or_ordr_core::audit::Fidelity::EngineApprox),
            count(or_ordr_core::audit::Fidelity::Alias),
            families.len()
        );
    }
    match report
        .rows
        .iter()
        .find(|row| row.is_isekai())
        .and_then(|row| row.log.as_ref())
    {
        Some(log) => println!(
            "isekai (악몽): {} - {} clears / {} episodes",
            short_name(&log.file),
            log.clears,
            log.episodes
        ),
        None => println!("isekai (악몽): no log exists"),
    }
    println!("status: {}", if report.pass { "PASS" } else { "FAIL" });
    std::process::exit(if report.pass { 0 } else { 1 });
}
