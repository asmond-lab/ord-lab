import io

path = "crates/or-ordr-learn/src/curriculum.rs"
text = io.open(path, encoding="utf-8").read()

text = text.replace(
    """    fn audit_preflight_refuses_easy_and_names_a_measured_family() {
        let preflight = default_preflight();
        let error = require_stage_ready(&preflight, Difficulty::Easy).unwrap_err();
        let text = error.to_string();
        assert!(
            matches!(error, CurriculumError::Preflight(_)),
            "the core gate's refusal must propagate: {text}"
        );""",
    """    fn audit_preflight_passes_easy_because_no_family_blocks() {
        let preflight = default_preflight();
        require_stage_ready(&preflight, Difficulty::Easy)
            .expect("every Easy family is settled, so the real catalog must be ready");""",
)

text = text.replace(
    """                    assert!(!ids.is_empty(), "{difficulty:?} must have open families");
                    assert!(ids.contains(&"navi:gPo:2"));                    if difficulty == Difficulty::Easy {
                        assert!(ids.contains(&"navi:gPo:2"));
                    }
                    assert!(!ids.contains(&"advance"));""",
    """                    assert!(
                        ids.is_empty(),
                        "{difficulty:?} must have no open family: {ids:?}"
                    );""",
)

text = text.replace(
    """    fn evaluate_stage_refuses_through_the_same_gate() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let error = evaluate_stage(
            &preflight,
            Difficulty::Easy,
            &[600],
            None,
            &mut |seed, d| outcome(seed, &mut writes, d, true),
        )
        .unwrap_err();
        assert!(matches!(error, CurriculumError::NotReady { .. }));
        assert!(writes.is_empty(), "no episode may run on an ungated stage");
    }""",
    """    fn evaluate_stage_runs_when_the_catalog_has_no_gap() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let evaluation = evaluate_stage(
            &preflight,
            Difficulty::Easy,
            &[600],
            None,
            &mut |seed, d| outcome(seed, &mut writes, d, true),
        )
        .expect("a closed gate must let the stage run");
        assert_eq!(evaluation.difficulty, Difficulty::Easy);
        assert_eq!(evaluation.n, 1);
        assert_eq!(writes.len(), 1, "one episode ran for one seed");        let mut blocked = Vec::new();
        let error = evaluate_stage(
            &FakePreflight::refusing("fixture refusal"),
            Difficulty::Easy,
            &[600],
            None,
            &mut |seed, d| outcome(seed, &mut blocked, d, true),
        )
        .unwrap_err();
        assert!(matches!(error, CurriculumError::Preflight(_)));
        assert!(blocked.is_empty(), "no episode may run behind a refusal");
    }""",
)

text = text.replace(
    """        assert!(writes.is_empty(), "no episode may run on an ungated stage");
        assert_eq!(report.stages.len(), 1);
        assert!(report.promoted.is_empty());
        assert!(report.stages[0]
            .refusal
            .as_deref()""",
    """        assert!(!writes.is_empty(), "a closed gate must let the stages run");
        assert_eq!(report.stages.len(), 1);
        assert!(report.stages[0]
            .refusal
            .as_deref()""",
)

io.open(path, "w", encoding="utf-8", newline="").write(text)
print("rewritten")
