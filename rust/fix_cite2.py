import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

old = (
    '            r#"out-of-episode (:5204 `call IssueImmediateOrder(f9F,"stop")` is the FtF teleport '
    "snap and :5234 and the issue-target attack call are cast/teleport helpers, so the map itself "
    "orders no per-unit station;"
)
new = (
    '            r#"out-of-episode (:5204 `call IssueImmediateOrder(f9F,"stop")` is the FtF teleport '
    "snap and the two issue-target attack calls in the cast handlers are teleport helpers, so the "
    "map itself orders no per-unit station;"
)

line = lines[506]
assert line.startswith(old), line[:120]
lines[506] = new + line[len(old):]
io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("ok")
