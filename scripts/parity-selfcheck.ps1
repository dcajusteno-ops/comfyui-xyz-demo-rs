# S0.6 parity 自检：启动 Go 版 exe（--web + DSH_E2E=1，项目内 .scratch/parity-go），
# 用 scripts/parity.mjs 对 Go vs Go 跑一遍，验证对拍工具本身可用。
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\parity-selfcheck.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$srcExe = Join-Path (Split-Path $root -Parent) 'comfyui-xyz-demo\ComfyUI-XYZ-Web.exe'
$dir = Join-Path $root '.scratch\parity-go'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Copy-Item $srcExe (Join-Path $dir 'ComfyUI-XYZ-Web.exe') -Force
Get-Process -Name 'ComfyUI-XYZ-Web' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500

$env:DSH_E2E = '1'
$env:PORT = '9988'
$p = Start-Process -FilePath (Join-Path $dir 'ComfyUI-XYZ-Web.exe') -ArgumentList '--web' -WorkingDirectory $dir -PassThru -WindowStyle Hidden
$ready = $false
for ($i = 0; $i -lt 40; $i++) {
  Start-Sleep -Milliseconds 500
  try {
    $r = Invoke-WebRequest -UseBasicParsing -Uri 'http://127.0.0.1:9988/' -TimeoutSec 2
    if ($r.StatusCode -eq 200) { $ready = $true; break }
  } catch { }
}
try {
  if (-not $ready) { throw 'Go --web 未就绪（9988）' }
  Push-Location $root
  node scripts/parity.mjs --go http://127.0.0.1:9988 --rust http://127.0.0.1:9988 --out .scratch/parity/selfcheck.json
  $code = $LASTEXITCODE
  Pop-Location
  if ($code -ne 0) { throw "parity 自检失败（退出码 $code）" }
} finally {
  Get-Process -Name 'ComfyUI-XYZ-Web' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 500
}
Write-Host 'parity 自检通过（Go vs Go）'
