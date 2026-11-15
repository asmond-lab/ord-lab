import io

path = "crates/or-ordr-learn/src/curriculum.rs"
text = io.open(path, encoding="utf-8").read()

text = text.replace(
    """        assert!(
            !expected.is_empty(),
            "the Easy gate must have open families"
        );
        assert!(!can_promote(Difficulty::Easy, 1.0, &gaps, THRESHOLD));""",
    """        assert!(
            expected.is_empty(),
            "every Easy family is settled, so the catalog must report no gap"
        );
        assert!(can_promote(Difficulty::Easy, 1.0, &gaps, THRESHOLD));""",
)

text = text.replace(
    """        assert!(
            ids.contains(&"navi:gPo:2"),
            "Hard gaps do not name navi:gPo:2"
        );""",
    """        assert!(
            ids.is_empty(),
            "every Hard family is settled, so no id may remain: {ids:?}"
        );""",
)

text = text.replace(
    """        let easy = audit::family_gaps_for(Difficulty::Easy, FidelityMode::Off);
        assert!(!easy.is_empty(), "the Easy gate must have open families");
        assert_eq!(audit_stage_gaps(Difficulty::Easy).len(), easy.len());""",
    """        let easy = audit::family_gaps_for(Difficulty::Easy, FidelityMode::Off);
        assert!(easy.is_empty(), "the Easy gate is closed, no family may block");
        assert_eq!(audit_stage_gaps(Difficulty::Easy).len(), easy.len());""",
)

text = text.replace(
    """        let preflight = FakePreflight::ok();
        for difficulty in Difficulty::ALL {
            let error = require_stage_ready(&preflight, difficulty).unwrap_err();""",
    """        let preflight = FakePreflight::ok();
        for difficulty in Difficulty::ALL {
            require_stage_ready(&preflight, difficulty)
                .expect("every family is settled, so every stage is ready");
        }
        for difficulty in Difficulty::ALL {
            let error = require_stage_ready(&FakePreflight::refuses(), difficulty).unwrap_err();""",
)

text = text.replace(
    """    fn the_closed_preflight_refuses_everything() {""",
    """    fn the_preflight_reports_the_catalogs_answer_not_a_constant() {""",
)

text = text.replace(
    """        assert!(!stage_gaps(Difficulty::Easy).is_empty());""",
    """        assert!(stage_gaps(Difficulty::Easy).is_empty());""",
)

io.open(path, "w", encoding="utf-8", newline="").write(text)
print("rewritten")
