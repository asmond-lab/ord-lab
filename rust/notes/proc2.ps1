$p = Get-Process -Name or-ordr-cli -ErrorAction SilentlyContinue
if ($p) {
    foreach ($x in $p) { "Id=$($x.Id) CPU=$($x.CPU) WS=$([math]::Round($x.WorkingSet64/1MB))MB" }
} else {
    "NONE"
}
