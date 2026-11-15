import io

path = "crates/or-ordr-core/src/audit.rs"
text = io.open(path, encoding="utf-8").read()

text = text.replace(
    '    const EXPECTED_OFF_GAPS: [&str; 2] = ["navi:gPo:2", "trait"];',
    '    const EXPECTED_OFF_GAPS: [&str; 1] = ["navi:gPo:2"];',
)
text = text.replace("assert_eq!(gaps.len(), 2);", "assert_eq!(gaps.len(), 1);")
text = text.replace('"2 action families not full"', '"1 families not full"')
text = text.replace("assert_eq!(isekai.gaps().len(), 7);", "assert_eq!(isekai.gaps().len(), 6);")

io.open(path, "w", encoding="utf-8", newline="").write(text)
print("done")
