import io

path = "crates/or-ordr-learn/src/curriculum.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

start = next(i for i, l in enumerate(lines) if "CurriculumError::NotReady { gaps, .. } =>" in l)
end = next(
    i
    for i in range(start, start + 25)
    if "other => panic!(\"expected NotReady at" in lines[i]
)

replacement = [
    "                other => panic!(",
    '                    "a refusing preflight must surface as Preflight at {difficulty:?}, got {other:?}"',
    "                ),",
]
lines[start : end + 1] = replacement

io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("cut lines", start + 1, "to", end + 1)
