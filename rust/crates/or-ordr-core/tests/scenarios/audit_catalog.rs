//! The catalog's own honesty check: a `Full` or `Alias` verdict must be earned.
//!
//! `audit::family_blocks` trusts `Fidelity::Full` and `Fidelity::Alias` without reading either
//! field, so the verdict itself is the evidence. This test enforces the shape that verdict claims:
//! no remaining gap, and a reason that names at least one map `:LINE` citation.

use or_ordr_core::audit::{catalog, Family, Fidelity};

/// True when `text` carries at least one `:LINE` map citation (`:` followed by a digit).
fn cites_a_line(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes
        .iter()
        .enumerate()
        .any(|(index, byte)| *byte == b':' && bytes.get(index + 1).is_some_and(u8::is_ascii_digit))
}

/// Every violation of the earned-verdict contract for one `Full`/`Alias` family.
fn violations(family: &Family) -> Vec<String> {
    let mut out = Vec::new();
    if family.reason.trim().is_empty() {
        out.push(format!("{} has an empty reason", family.id));
    } else if !cites_a_line(&family.reason) {
        out.push(format!("{} reason cites no :LINE", family.id));
    }
    if !family.remaining_unmodelled.is_empty() {
        out.push(format!(
            "{} is {:?} but still lists a remaining gap: {:?}",
            family.id, family.fidelity, family.remaining_unmodelled
        ));
    }
    out
}

fn fixture(fidelity: Fidelity, reason: &str, remaining: &[&str]) -> Family {
    Family {
        id: "fixture",
        fidelity,
        reason: reason.to_owned(),
        remaining_unmodelled: remaining.iter().map(|item| (*item).to_owned()).collect(),
        engine_external: Vec::new(),
        isekai_only: false,
    }
}

#[test]
fn test_action_family_full_is_earned() {
    let families = catalog();
    let mut inspected = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for family in &families {
        if !matches!(family.fidelity, Fidelity::Full | Fidelity::Alias) {
            continue;
        }
        inspected += 1;
        failures.extend(violations(family));
    }
    assert!(
        inspected > 0,
        "the catalog exposed no Full/Alias family to inspect"
    );
    assert!(
        failures.is_empty(),
        "a Full/Alias verdict is not earned:\n{}",
        failures.join("\n")
    );
    eprintln!("earned-full: inspected {inspected} Full/Alias families");
}

/// The check must reject a `Full` family that still lists a remaining gap, and it must reject a
/// reason with no map-line citation; a `Partial` family is out of scope and is skipped.
#[test]
fn a_full_family_with_a_remaining_gap_is_rejected() {
    let open = fixture(Fidelity::Full, "modelled at :1", &["still open"]);
    let found = violations(&open);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("still lists a remaining gap"),
        "{found:?}"
    );

    let earned = fixture(Fidelity::Full, "modelled at :1", &[]);
    assert!(violations(&earned).is_empty());

    let uncited = fixture(Fidelity::Alias, "the linear-policy feature kind", &[]);
    assert_eq!(violations(&uncited).len(), 1);

    let blank = fixture(Fidelity::Full, "   ", &[]);
    assert_eq!(violations(&blank).len(), 1);
}
