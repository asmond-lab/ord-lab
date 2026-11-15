import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

line = lines[506]
line = line.replace(
    ":5234/:22145 the attack issues are cast/teleport helpers",
    ":5234 and the issue-target attack call are cast/teleport helpers",
)
lines[506] = line
io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("ok")
