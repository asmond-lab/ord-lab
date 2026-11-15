];

/// The full catalog, one [`Family`] per action family (65).
pub fn catalog() -> Vec<Family> {
    SPECS
        .iter()
        .map(|spec| Family {
            id: spec.id,
            fidelity: spec.fidelity,
            reason: spec.reason.to_owned(),
            remaining_unmodelled: spec
                .remaining
                .iter()
                .map(|item| (*item).to_owned())
                .collect(),
            engine_external: spec
                .engine_external
                .iter()
                .map(|(url, quote, residual)| EngineExternal {
                    url: (*url).to_owned(),
                    quote: (*quote).to_owned(),
                    residual: (*residual).to_owned(),
                })
                .collect(),
            isekai_only: spec.isekai_only,
        })
        .collect()
}

/// True when the catalog holds exactly [`FAMILY_COUNT`] families with unique ids.
pub fn catalog_is_intact() -> bool {
    if SPECS.len() != FAMILY_COUNT {
        return false;
    }
    let mut seen = HashSet::with_capacity(SPECS.len());
    SPECS.iter().all(|spec| seen.insert(spec.id))
}

/// `isekai-only` string markers. The scope rule is a filter over the audit text, never a
/// reachability check: an item tagged with one of these is dropped from the Off-mode remainder.
const ISEKAI_ONLY_MARKERS: &[&str] = &[
    "isekai-only",
    "dx(이세계)",
    "(이세계)",
    "dx only",
    "unless dx",
];

/// Casefold and drop every non-alphanumeric character (the R2 normal form).
fn normalize(text: &str) -> String {
    text.chars()
        .filter(char::is_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect()
}

/// Drop all whitespace. The evidence document wraps one long URL across two lines, so a URL is
/// checked against the document with whitespace removed on both sides.
fn strip_whitespace(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// The first whitespace-delimited token of a `url` field (catalog fields may carry a parenthetical
/// source note after the URL).
fn url_token(url: &str) -> &str {
    url.split_whitespace().next().unwrap_or("")
}

/// Is the audit item tagged as isekai-only? A plain string filter over [`ISEKAI_ONLY_MARKERS`].
pub fn is_isekai_only(item: &str) -> bool {
    ISEKAI_ONLY_MARKERS
        .iter()
        .any(|marker| item.contains(marker))
}

/// Split one audit string on top-level commas/semicolons (not inside parentheses). The audit packs
/// several gaps into one entry and only the isekai-tagged parts may be scoped away.
fn split_items(item: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    for ch in item.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth -= 1;
                current.push(ch);
            }
            ',' | ';' if depth == 0 => {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    parts.push(trimmed.to_owned());
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        parts.push(trimmed.to_owned());
    }
    parts
}

/// Is an `EngineApprox` family backed by the registered engine-external evidence?
///
/// The order is structural and must not be reordered:
/// 1. a family that is not `EngineApprox` is never evidenced;
/// 2. R1: every URL named by the family appears as a token in `evidence_doc`, and each entry
///    carries a URL, a verbatim quote and the residual it covers (the older shape rule, so this
///    predicate implies the old one);
/// 3. R2: every remaining-unmodelled item is covered by some entry's residual after casefolding
///    and collapsing non-alphanumerics to nothing.
///
/// An empty document fails R1 for every family: the gate is fail-closed when its evidence is
/// unreadable.
pub fn engine_approx_evidenced(fam: &Family, evidence_doc: &str) -> bool {
    if fam.fidelity != Fidelity::EngineApprox {
        return false;
    }
    if fam.engine_external.is_empty() {
        return false;
    }
    let doc = strip_whitespace(evidence_doc);
    if doc.is_empty() {
        return false;
    }
    for entry in &fam.engine_external {
        let token = url_token(&entry.url);
        if !token.starts_with("http")
            || entry.quote.trim().is_empty()
            || entry.residual.trim().is_empty()
        {
            return false;
        }
        if !doc.contains(token) {
            return false;
        }
    }
    for item in &fam.remaining_unmodelled {
        let needle = normalize(item);
        if needle.is_empty() {
            return false;
        }
        if !fam
            .engine_external
            .iter()
            .any(|entry| normalize(&entry.residual).contains(&needle))
        {
            return false;
        }
    }
    true
}

/// The gate, against an explicit evidence document (the public entry point uses [`EVIDENCE_DOC`]).
fn family_gaps_with(difficulty: Difficulty, mode: Mode, evidence_doc: &str) -> Vec<&'static str> {
    // The map scopes action families by MODE only; no family appears on one difficulty and not
    // another, so `difficulty` is validated and forwarded but never used to hide a gap.
    debug_assert!(Difficulty::ALL.contains(&difficulty));
    let mut gaps = Vec::new();
    for fam in catalog() {
        match fam.fidelity {
            Fidelity::Full | Fidelity::Alias => {}
            Fidelity::EngineApprox => {
                if !engine_approx_evidenced(&fam, evidence_doc) {
                    gaps.push(fam.id);
                }
            }
            Fidelity::Partial => {
                if mode == Mode::Off && !fam.remaining_unmodelled.is_empty() {
                    let in_scope = fam
                        .remaining_unmodelled
                        .iter()
                        .flat_map(|item| split_items(item))
                        .filter(|part| !is_isekai_only(part))
                        .count();
                    // Every remaining item is isekai-tagged: out of scope with dx off.
                    if in_scope == 0 {
                        continue;
                    }
                }
                gaps.push(fam.id);
            }
        }
    }
    gaps
}

/// Ids of every family that blocks training/evaluation at `difficulty` / `mode`.
///
/// A family blocks unless it is `Full`, or `EngineApprox` and evidenced, or `Partial` whose entire
/// split remainder is isekai-tagged while `mode` is [`Mode::Off`]. With the documented statuses
/// this is 14 families at every difficulty with dx off, 18 with it on.
pub fn family_gaps_for(difficulty: Difficulty, mode: Mode) -> Vec<&'static str> {
    family_gaps_with(difficulty, mode, EVIDENCE_DOC)
}

/// Refuse unless no family gap is open at `difficulty` / `mode`.
///
/// Fail-closed: a catalog that cannot be evaluated is an error, and an unreadable evidence
/// document turns every `EngineApprox` family into a gap. Call this as the first statement of any
/// promotion or training-trigger function.
pub fn require_eval_ready(difficulty: Difficulty, mode: Mode) -> Result<(), GateError> {
    if !catalog_is_intact() {
        return Err(GateError::CatalogNotEvaluable {
            detail: "the 65-family catalog is missing entries or has duplicate ids",
        });
    }
    let gaps = family_gaps_for(difficulty, mode);
    if gaps.is_empty() {
        Ok(())
    } else {
        Err(GateError::FamiliesNotReady {
            difficulty,
            mode,
            gaps,
        })
    }
}

/// The strict "unit count 0" reading: a WIN with zero line units at the end of the run.
///
/// `ordr/curriculum.py` measures this as `env.result().ucz_strict`: a win with `len(env.line) == 0`
/// under any ending, not only the map's round-65 snapshot (easy ends entering round 41).
pub fn unit_count_zero(win: bool, line_count: usize) -> bool {
    win && line_count == 0
}

/// The literal map reading of "유닛 카운트 0": a WIN whose `qp` snapshot is 0.
///
/// The map's ending handler `uBt` (:71648 `war3map-recovered.j`) prints
/// "|cffff0000유닛 카운트 0|r 을 달성하셨습니다!" when `CO[ZBt] and qp[ZBt]==0 and` the player is
/// still PLAYING. `qp` is not maintained on the fly: `o0o` copies the line count into it once,
/// only when round 65 is entered - `:62327  if ffo==65 then` / `:62332  set qp[t0o]=iv[t0o]`
/// (the file's only `set qp[` write). Below round 65 `qp` keeps its reset default 0, so `qp==0`
/// is vacuously true for every winner and this reading degenerates into the plain win rate. It is
/// kept here, separate from [`unit_count_zero`], because it is what the map literally tests.
pub fn unit_count_zero_map(win: bool, qp: i32) -> bool {
    win && qp == 0
}

#[cfg(test)]
mod fidelity_gate_tests {
    use super::*;

    const EXPECTED_OFF_GAPS: [&str; 14] = [
        "berry_shop",
        "fuse_recipe",
        "hidden",
        "move_stop",
        "navi:CPo:1",
        "navi:CPo:2",
        "navi:CPo:3",
        "navi:UPo:1",
        "navi:gPo:1",
        "navi:gPo:2",
        "navi:gPo:3",
        "open_evolution",
        "story_portal",
        "trait",
    ];

    const ISEKAI_ONLY_GAPS: [&str; 4] = [
        "buy_h0aw",
        "fuse",
        "navi:PPo:1",
        "navi:PPo:2",
    ];

    fn census() -> (usize, usize, usize, usize, usize) {
        let families = catalog();
        let count = |fidelity: Fidelity| {
            families
                .iter()
                .filter(|family| family.fidelity == fidelity)
                .count()
        };
        (
            families.len(),
            count(Fidelity::Full),
            count(Fidelity::Partial),
            count(Fidelity::EngineApprox),
            count(Fidelity::Alias),
        )
    }

    fn family(id: &str) -> Family {
        catalog()
            .into_iter()
            .find(|family| family.id == id)
            .unwrap_or_else(|| panic!("no family {id}"))
    }

    #[test]
    fn catalog_has_sixty_five_families_with_the_measured_census() {
        assert_eq!(census(), (65, 29, 18, 16, 2));
        assert!(catalog_is_intact());
    }

    #[test]
    fn easy_off_gaps_are_the_fourteen_open_families() {
        let gaps = family_gaps_for(Difficulty::Easy, Mode::Off);
        assert_eq!(gaps, EXPECTED_OFF_GAPS.to_vec());
        assert_eq!(gaps.len(), 14);
        assert!(
            !gaps.contains(&"navi:PPo:3"),
            "navi:PPo:3 is Full on the base ItemData.slk `soul` extraction"
        );
    }

    #[test]
    fn non_isekai_gaps_are_identical_at_all_six_difficulties() {
        for difficulty in Difficulty::ALL {
            assert_eq!(
                family_gaps_for(difficulty, Mode::Off),
                EXPECTED_OFF_GAPS.to_vec(),
                "difficulty {difficulty:?} must not change the Off-mode gap set"
            );
        }
    }

    #[test]
    fn isekai_adds_exactly_four_families() {
        let off = family_gaps_for(Difficulty::Easy, Mode::Off);
        let isekai = family_gaps_for(Difficulty::Easy, Mode::Isekai);
        let added: Vec<&'static str> = isekai
            .iter()
            .copied()
            .filter(|id| !off.contains(id))
            .collect();
        assert_eq!(added, ISEKAI_ONLY_GAPS.to_vec());
        assert_eq!(isekai.len(), off.len() + 4);
        // Removing the four gives back the Off set exactly.
        let mut narrowed = isekai.clone();
        narrowed.retain(|id| !ISEKAI_ONLY_GAPS.contains(id));
        assert_eq!(narrowed, off);
    }

    #[test]
    fn r1_rejects_a_url_that_is_not_in_the_document() {
        let mut fam = family("search");
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));
        fam.engine_external[0].url = "https://example.invalid/not-registered".to_owned();
        assert!(!engine_approx_evidenced(&fam, EVIDENCE_DOC));
    }

    #[test]
    fn r2_rejects_a_residual_the_document_does_not_cover() {
        let mut fam = family("search");
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));
        fam.remaining_unmodelled
            .push("a residual that no registered entry states".to_owned());
        assert!(!engine_approx_evidenced(&fam, EVIDENCE_DOC));
    }

    #[test]
    fn r1_and_r2_accept_a_registered_url_and_a_covered_residual() {
        let fam = Family {
            id: "synthetic",
            fidelity: Fidelity::EngineApprox,
            reason: "test fixture".to_owned(),
            remaining_unmodelled: vec!["target acquisition".to_owned()],
            engine_external: vec![EngineExternal {
                url: "https://github.com/lep/jassdoc/blob/master/common.j".to_owned(),
                quote: "Sets a unit's acquire range.".to_owned(),
                residual: "native target acquisition by uacq, which the env does not model".to_owned(),
            }],
            isekai_only: false,
        };
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));

        // Same family, evidence document removed: R1 fails closed.
        assert!(!engine_approx_evidenced(&fam, ""));
        // The old shape rule still applies: a blank quote is refused.
        let mut blank = fam.clone();
        blank.engine_external[0].quote = "   ".to_owned();
        assert!(!engine_approx_evidenced(&blank, EVIDENCE_DOC));
    }

    #[test]
    fn partial_ids_are_unchanged_by_the_predicate() {
        for fam in catalog() {
            if fam.fidelity == Fidelity::Partial {
                assert!(
                    !engine_approx_evidenced(&fam, EVIDENCE_DOC),
                    "{} is Partial and must never be evidenced as engine-approx",
                    fam.id
                );
            }
        }
        // With no evidence at all only the 16 engine-approx families are added: the Partial ids
        // the gate reports are identical to the ones it reports with the registered document.
        let with_doc: Vec<&'static str> = family_gaps_for(Difficulty::Easy, Mode::Off);
        let without_doc: Vec<&'static str> =
            family_gaps_with(Difficulty::Easy, Mode::Off, "");
        let partial_ids = |ids: &[&'static str]| -> Vec<&'static str> {
            ids.iter()
                .copied()
                .filter(|id| family(id).fidelity == Fidelity::Partial)
                .collect()
        };
        assert_eq!(partial_ids(&with_doc), partial_ids(&without_doc));
        assert_eq!(partial_ids(&with_doc), EXPECTED_OFF_GAPS.to_vec());
        assert_eq!(without_doc.len(), EXPECTED_OFF_GAPS.len() + 16);
    }

    #[test]
    fn require_eval_ready_refuses_when_gaps_exist() {
        for difficulty in Difficulty::ALL {
            let gate = require_eval_ready(difficulty, Mode::Off);
            assert!(gate.is_err(), "{difficulty:?} must be refused");
            let error = gate.unwrap_err();
            assert_eq!(error.gaps(), EXPECTED_OFF_GAPS);
            assert!(error.to_string().contains("14 action families not full"));
        }
        let isekai = require_eval_ready(Difficulty::Easy, Mode::Isekai).unwrap_err();
        assert_eq!(isekai.gaps().len(), 18);
    }

    #[test]
    fn strict_unit_count_disagrees_with_the_literal_qp_reading() {
        // Easy clears entering round 41, so the round-65 snapshot never runs and qp keeps 0 while
        // 65 line units are still alive: the map's literal check would claim "unit count 0".
        assert!(!unit_count_zero(true, 65));
        assert!(unit_count_zero_map(true, 0));
        assert_ne!(unit_count_zero(true, 65), unit_count_zero_map(true, 0));
        // At and after the snapshot the two agree: qp is the line count, so qp=65 refuses both.
        assert!(!unit_count_zero_map(true, 65));
        assert!(!unit_count_zero(false, 0));
    }

    #[test]
    fn every_engine_approx_family_is_evidenced_by_the_registered_document() {
        for fam in catalog() {
            if fam.fidelity == Fidelity::EngineApprox {
                assert!(
                    engine_approx_evidenced(&fam, EVIDENCE_DOC),
                    "{} is engine-approx without registered evidence",
                    fam.id
                );
            }
        }
    }

    #[test]
    fn isekai_only_flags_mark_the_four_scoped_families() {
        let flagged: Vec<&'static str> = catalog()
            .iter()
            .filter(|family| family.isekai_only)
            .map(|family| family.id)
            .collect();
        assert_eq!(flagged, ISEKAI_ONLY_GAPS.to_vec());
        // The flag is a recording, not the gate: the filter re-derives the same four.
        for id in ISEKAI_ONLY_GAPS {
            let fam = family(id);
            let parts: Vec<String> = fam
                .remaining_unmodelled
                .iter()
                .flat_map(|item| split_items(item))
                .collect();
            assert!(!parts.is_empty());
            assert!(parts.iter().all(|part| is_isekai_only(part)), "{id}");
        }
    }
}
