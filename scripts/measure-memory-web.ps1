# 内存基线测量（--web 模式，仅 Go 宿主，无 WebView2）。
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\measure-memory-web.ps1
$ErrorActionPreference = 'SilentlyContinue'
$root = Split-Path $PSScriptRoot -Parent
$srcExe = Join-Path (Split-Path $root -Parent) 'comfyui-xyz-demo\ComfyUI-XYZ-Web.exe'
$dir = Join-Path $root '.scratch\mem-baseline'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Copy-Item $srcExe (Join-Path $dir 'ComfyUI-XYZ-Web.exe') -Force
Set-Location $dir
$env:DSH_E2E = '1'
$env:PORT = '9987'
$p = Start-Process -FilePath (Join-Path $dir 'ComfyUI-XYZ-Web.exe') -ArgumentList '--web' -WorkingDirectory $dir -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 8
$all = Get-CimInstance Win32_Process
$ids = @($p.Id)
$changed = $true
while ($changed) {
  $changed = $false
  foreach ($proc in $all) {
    if (($ids -contains [int]$proc.ParentProcessId) -and ($ids -notcontains [int]$proc.ProcessId)) { $ids += [int]$proc.ProcessId; $changed = $true }
  }
}
foreach ($id in $ids) {
  $proc = $all | Where-Object { $_.ProcessId -eq $id } | Select-Object -First 1
  $gp = Get-Process -Id $id -ErrorAction SilentlyContinue
  if ($proc -and $gp) {
    "{0} {1} WS={2}MB Private={3}MB" -f $id, $proc.Name, [math]::Round($gp.WorkingSet64/1MB,1), [math]::Round($gp.PrivateMemorySize64/1MB,1)
  }
}
try { $r = Invoke-WebRequest -UseBasicParsing -Uri 'http://127.0.0.1:9987/' -TimeoutSec 3; "HTTP=" + $r.StatusCode + " len=" + $r.RawContentLength } catch { "HTTP_ERR=" + $_.Exception.Message }
foreach ($id in ($ids | Sort-Object -Descending)) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
Start-Sleep -Seconds 1
Get-Process -Name 'ComfyUI-XYZ-Web' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
