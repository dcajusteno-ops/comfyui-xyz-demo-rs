# Run Playwright E2E specs (source project) against the Rust release exe.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\run-e2e-rust.ps1 [-Spec smoke] [-Port 5199]
# Prereq: ComfyUI-XYZ-Web.exe built by scripts\build-exe.ps1; source project node_modules present.
param(
  [string]$Spec = "",
  [int]$Port = 5199
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root "ComfyUI-XYZ-Web.exe"
if (-not (Test-Path $exe)) { throw "missing $exe (run scripts\build-exe.ps1 first)" }
$src = Join-Path (Split-Path $root -Parent) "comfyui-xyz-demo\desktop-source"
if (-not (Test-Path (Join-Path $src "node_modules\playwright\cli.js"))) { throw "missing playwright in $src" }

$work = Join-Path $root ".scratch\e2e-rust"
New-Item -ItemType Directory -Force -Path $work | Out-Null
Get-Process comfyui-xyz,ComfyUI-XYZ-Web -ErrorAction SilentlyContinue | Stop-Process -Force

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $exe
$psi.WorkingDirectory = $work
$psi.UseShellExecute = $false
$psi.EnvironmentVariables["DSH_E2E"] = "1"
$psi.EnvironmentVariables["PORT"] = "$Port"
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$proc = [System.Diagnostics.Process]::Start($psi)
$ready = $false
for ($i = 0; $i -lt 60; $i++) {
  try {
    $r = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:$Port/" -TimeoutSec 2
    if ($r.StatusCode -eq 200) { $ready = $true; break }
  } catch {}
  Start-Sleep -Milliseconds 500
}
if (-not $ready) {
  Get-Process comfyui-xyz,ComfyUI-XYZ-Web -ErrorAction SilentlyContinue | Stop-Process -Force
  throw "rust exe did not become ready on port $Port"
}

Push-Location $src
try {
  $env:DSH_EXE = "1"
  $env:PORT = "$Port"
  $target = if ($Spec) { "e2e\$Spec.spec.ts" } else { "e2e" }
  & node node_modules/playwright/cli.js test $target --reporter=line
  $code = $LASTEXITCODE
} finally {
  Pop-Location
  Get-Process comfyui-xyz,ComfyUI-XYZ-Web -ErrorAction SilentlyContinue | Stop-Process -Force
}
exit $code
