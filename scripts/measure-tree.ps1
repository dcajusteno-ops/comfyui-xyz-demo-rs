# 测量指定进程名（默认 ComfyUI-XYZ-Web）的进程树内存，输出 JSON（单行）。
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\measure-tree.ps1 [-Name ComfyUI-XYZ-Web]
param([string]$Name = 'ComfyUI-XYZ-Web')
$ErrorActionPreference = 'SilentlyContinue'
$all = Get-CimInstance Win32_Process
$root = $all | Where-Object { $_.Name -eq "$Name.exe" } | Select-Object -First 1
if (-not $root) {
  Write-Output '{"error":"not running","total_ws_mb":0,"total_private_mb":0,"processes":[]}'
  exit 0
}
$ids = @([int]$root.ProcessId)
$changed = $true
while ($changed) {
  $changed = $false
  foreach ($proc in $all) {
    if (($ids -contains [int]$proc.ParentProcessId) -and ($ids -notcontains [int]$proc.ProcessId)) {
      $ids += [int]$proc.ProcessId
      $changed = $true
    }
  }
}
$rows = @()
foreach ($id in $ids) {
  $proc = $all | Where-Object { $_.ProcessId -eq $id } | Select-Object -First 1
  $gp = Get-Process -Id $id -ErrorAction SilentlyContinue
  if ($proc -and $gp) {
    $kind = 'host'
    if ($proc.Name -eq 'msedgewebview2.exe') {
      if ($proc.CommandLine -match '--type=([a-z-]+)') { $kind = $Matches[1] } else { $kind = 'webview-browser' }
    }
    $rows += [pscustomobject]@{
      pid = $id
      name = $proc.Name
      kind = $kind
      ws_mb = [math]::Round($gp.WorkingSet64 / 1MB, 1)
      private_mb = [math]::Round($gp.PrivateMemorySize64 / 1MB, 1)
    }
  }
}
$totalWs = [math]::Round(($rows | Measure-Object ws_mb -Sum).Sum, 1)
$totalPrivate = [math]::Round(($rows | Measure-Object private_mb -Sum).Sum, 1)
[pscustomobject]@{
  total_ws_mb = $totalWs
  total_private_mb = $totalPrivate
  process_count = $rows.Count
  processes = $rows
} | ConvertTo-Json -Depth 4 -Compress
