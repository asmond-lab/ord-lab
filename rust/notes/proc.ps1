$p = Get-Process -Id 51380 -ErrorAction SilentlyContinue
if ($p) {
    "CPU=$($p.CPU) WS=$([math]::Round($p.WorkingSet64/1MB))MB THREADS=$($p.Threads.Count)"
} else {
    "GONE"
}
