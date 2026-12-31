# 构建 Rust 版单文件 exe（对齐 Go 版 scripts/build-exe.ps1 的产物位置与命名）。
# 注意：assets\dist\data\prompt-library\ 已由 scripts\import-obsidian-kb.py 从 comfyui-Obsidian 导入；打包请带 -SkipDistSync，以免被旧源项目 dist 覆盖。
# 用法：在仓库根目录执行  powershell -ExecutionPolicy Bypass -File scripts\build-exe.ps1 -SkipDistSync
# 前置：Rust 工具链（cargo）；assets\dist 由源项目 vite build 产物同步（默认自动从同级 comfyui-xyz-demo 同步）。
param(
  [switch]$SkipDistSync
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$dist = Join-Path $root "assets\dist"
if (-not $SkipDistSync) {
  $srcDist = Join-Path (Split-Path $root -Parent) "comfyui-xyz-demo\desktop-source\dist"
  if (Test-Path (Join-Path $srcDist "index.html")) {
    Write-Host "[1/3] 同步前端产物 dist → assets\dist ..." -ForegroundColor Cyan
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    & robocopy $srcDist $dist /MIR /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy 同步 dist 失败（exit $LASTEXITCODE）" }
    $global:LASTEXITCODE = 0
  } else {
    Write-Host "[1/3] 未找到源项目 dist，沿用现有 assets\dist" -ForegroundColor DarkYellow
  }
} else {
  Write-Host "[1/3] 跳过 dist 同步（-SkipDistSync）" -ForegroundColor DarkYellow
}
if (-not (Test-Path (Join-Path $dist "index.html"))) { throw "assets\dist\index.html 不存在：请先同步前端产物" }

Write-Host "[2/3] cargo build --release -p xyz-app（内嵌 assets\dist + NoobAI 资源 + appicon.ico 图标）..." -ForegroundColor Cyan
cargo build --release -p xyz-app
if ($LASTEXITCODE -ne 0) { throw "cargo build 失败" }

Write-Host "[3/3] 完成：" -ForegroundColor Green
$exe = Join-Path $root "ComfyUI-XYZ-Web.exe"
Copy-Item (Join-Path $root "target\release\comfyui-xyz.exe") $exe -Force
$size = [math]::Round((Get-Item $exe).Length / 1MB, 1)
Write-Host "  $exe ($size MB) —— 双击运行：独立桌面窗口（WebView2）；加 --web 参数则用系统浏览器打开（run-exe.bat 可双击启动）"
