import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")
text = "\n".join(lines)

text = text.replace(
    """    const EXPECTED_OFF_GAPS: [&str; 5] = [
        "hidden",
        "move_stop",
        "navi:gPo:2",
        "story_portal",
        "trait",
    ];""",
    """    const EXPECTED_OFF_GAPS: [&str; 2] = ["navi:gPo:2", "trait"];""",
)
text = text.replace("assert_eq!(gaps.len(), 5);", "assert_eq!(gaps.len(), 2);")
text = text.replace('"5 action families not full"', '"2 action families not full"')
text = text.replace("assert_eq!(isekai.gaps().len(), 10);", "assert_eq!(isekai.gaps().len(), 7);")

io.open(path, "w", encoding="utf-8", newline="").write(text)
print("done")
