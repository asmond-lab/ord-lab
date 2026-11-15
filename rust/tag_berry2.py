import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

tags = [
    (
        "registered-account tier cet",
        "out-of-episode (:8280-:8293 gate, :9145 name source, :85582-:85679 literal table, "
        ":84789/:84813-:84819 kind 2, :35344/:35360/:35380 purchase branches; pinned by test "
        "berry::the_cet_tier_cannot_change_a_purchase): ",
    ),
    (
        "save-code load",
        "out-of-episode (:51359 slot restore, :51352 save-code gate, :51269/:51307 POINT parse, "
        ":28398-:28412 splitter; pinned by test "
        "berry::save_code_and_point_boxes_have_no_input_path): ",
    ),
]

done = []
for index, line in enumerate(lines):
    stripped = line.lstrip()
    if not stripped.startswith('"'):
        continue
    body = stripped[1:]
    for needle, prefix in tags:
        if body.startswith(needle) and "out-of-episode" not in body:
            indent = line[: len(line) - len(stripped)]
            lines[index] = indent + '"' + prefix + body
            done.append((index + 1, needle))

io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("tagged", done)
print("count", sum(1 for l in lines if "out-of-episode" in l))
