# Mesure Lucarne pendant quelques secondes : mémoire privée, processeur, objets Windows.
param([int]$Seconds = 10)
$list = Get-Process lucarne, guardian -ErrorAction Ignore
if (-not $list) { 'Lucarne n''est pas ouvert.'; exit 1 }
$before = @{}; $list | ForEach-Object { $before[$_.Id] = $_.TotalProcessorTime.TotalMilliseconds }
Start-Sleep $Seconds
foreach ($p in $list) {
    $p.Refresh()
    $wmi = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)"
    [pscustomobject]@{
        Programme    = $p.ProcessName
        'Actifs Mo'  = [math]::Round($wmi.WorkingSetPrivate / 1MB, 1)
        'Reserve Mo' = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
        'Coeur %'    = [math]::Round(($p.TotalProcessorTime.TotalMilliseconds - $before[$p.Id]) / $Seconds / 10, 2)
        Threads      = $p.Threads.Count
        Handles      = $p.HandleCount
    }
}