# 基线采集编排：把源项目 exe 复制到项目内 .scratch/baseline-app，带 WebView2 远程调试启动，
# 运行 scripts/capture-baseline.mjs（逐页签截图 + 内存），最后结束进程树。
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\capture-baseline.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$srcExe = Join-Path (Split-Path $root -Parent) 'comfyui-xyz-demo\ComfyUI-XYZ-Web.exe'
$dir = Join-Path $root '.scratch\baseline-app'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Copy-Item $srcExe (Join-Path $dir 'ComfyUI-XYZ-Web.exe') -Force

Get-Process -Name 'ComfyUI-XYZ-Web' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9222'
$p = Start-Process -FilePath (Join-Path $dir 'ComfyUI-XYZ-Web.exe') -WorkingDirectory $dir -PassThru
$ready = $false
for ($i = 0; $i -lt 40; $i++) {
  Start-Sleep -Milliseconds 750
  try {
    $r = Invoke-WebRequest -UseBasicParsing -Uri 'http://127.0.0.1:9222/json/version' -TimeoutSec 2
    if ($r.StatusCode -eq 200) { $ready = $true; break }
  } catch { }
}
if (-not $ready) {
  Get-Process -Name 'ComfyUI-XYZ-Web' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  throw 'WebView2 CDP 9222 未就绪'
}

Push-Location $root
try {
  node scripts/capture-baseline.mjs
  if ($LASTEXITCODE -ne 0) { throw "capture-baseline.mjs 退出码 $LASTEXITCODE" }
} finally {
  Pop-Location
  Get-Process -Name 'ComfyUI-XYZ-Web' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
}
Write-Host '基线采集完成：docs/BASELINE.md + docs/baseline/'
