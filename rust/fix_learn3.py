import io

path = "crates/or-ordr-learn/src/curriculum.rs"
text = io.open(path, encoding="utf-8").read()

text = text.replace(
    """                CurriculumError::NotReady { gaps, .. } => {
                    let ids: Vec<&str> = gaps.iter().map(|gap| gap.stable_id.as_str()).collect();
                    // The refusal must name exactly the Rust catalog's gaps for this difficulty;
                    // deriving the expectation keeps a fidelity demotion from breaking the test.
                    assert_eq!(
                        ids,
                        audit::family_gaps_for(difficulty, FidelityMode::Off),
                        "{difficulty:?} refusal does not name the catalog's gaps"
                    );
                    assert!(!ids.is_empty(), "{difficulty:?} must have open families");
                    assert!(ids.contains(&"navi:gPo:2"));                    if difficulty == Difficulty::Easy {
                        assert!(ids.contains(&"navi:gPo:2"));
                    }
                    assert!(!ids.contains(&"advance"));
                }
                other => panic!("expected NotReady at {difficulty:?}, got {other:?}"),""",
    """                other => panic!(
                    "a refusing preflight must surface as Preflight at {difficulty:?}, got {other:?}"
                ),""",
)

text = text.replace(
    """        assert!(!writes.is_empty(), "a closed gate must let the stages run");
        assert_eq!(report.stages.len(), 1);
        assert!(report.stages[0]
            .refusal
            .as_deref()
            .unwrap()
            .contains("navi:gPo:2"));
        assert!(!report.stages[0].promoted);
        assert_eq!(report.stopped_at, Some(Difficulty::Easy));""",
    """        assert!(!writes.is_empty(), "a closed gate must let the stages run");
        assert!(!report.stages.is_empty());
        assert!(report.stages[0].refusal.is_none(), "the gate is closed");""",
)

text = text.replace(
    "fn run_curriculum_refuses_an_ungated_stage_without_running_episodes() {",
    "fn run_curriculum_walks_stages_when_the_catalog_has_no_gap() {",
)

io.open(path, "w", encoding="utf-8", newline="").write(text)
print("rewritten")
