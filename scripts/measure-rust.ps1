# 测量 Rust 版 exe（默认 target/release/comfyui-xyz.exe）空载内存：启动、等待、测进程树、结束。
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\measure-rust.ps1 [-Exe <path>] [-WaitSeconds 10]
param(
  [string]$Exe = '',
  [int]$WaitSeconds = 10
)
$ErrorActionPreference = 'SilentlyContinue'
$root = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $root 'target\release\comfyui-xyz.exe' }
if (-not (Test-Path $Exe)) { throw "exe 不存在：$Exe（先 cargo build --release -p xyz-app）" }
$name = [System.IO.Path]::GetFileNameWithoutExtension($Exe)
Get-Process -Name $name -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500
$p = Start-Process -FilePath $Exe -WorkingDirectory (Split-Path $Exe -Parent) -PassThru
Start-Sleep -Seconds $WaitSeconds
$json = & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'measure-tree.ps1') -Name $name
$data = $json | ConvertFrom-Json
$data.processes | Format-Table -AutoSize
"TOTAL_WS_MB=" + $data.total_ws_mb
"TOTAL_PRIVATE_MB=" + $data.total_private_mb
"PROC_COUNT=" + $data.process_count
Get-Process -Name $name -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
