# 内存基线测量（桌面窗口模式）：把源项目 exe 复制到项目内 .scratch/mem-baseline 运行，
# 启动 15 秒后统计进程树 WorkingSet / Private，测完结束进程树。
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\measure-memory.ps1
$ErrorActionPreference = 'SilentlyContinue'
$root = Split-Path $PSScriptRoot -Parent
$srcExe = Join-Path (Split-Path $root -Parent) 'comfyui-xyz-demo\ComfyUI-XYZ-Web.exe'
$dir = Join-Path $root '.scratch\mem-baseline'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Copy-Item $srcExe (Join-Path $dir 'ComfyUI-XYZ-Web.exe') -Force
Set-Location $dir
$p = Start-Process -FilePath (Join-Path $dir 'ComfyUI-XYZ-Web.exe') -WorkingDirectory $dir -PassThru
Start-Sleep -Seconds 15
$all = Get-CimInstance Win32_Process
function Get-Tree([int]$rootId) {
  $ids = @($rootId)
  $changed = $true
  while ($changed) {
    $changed = $false
    foreach ($proc in $all) {
      if (($ids -contains [int]$proc.ParentProcessId) -and ($ids -notcontains [int]$proc.ProcessId)) {
        $ids += [int]$proc.ProcessId; $changed = $true
      }
    }
  }
  return $ids
}
$ids = Get-Tree $p.Id
$rows = @()
foreach ($id in $ids) {
  $proc = $all | Where-Object { $_.ProcessId -eq $id } | Select-Object -First 1
  if ($proc) {
    $gp = Get-Process -Id $id -ErrorAction SilentlyContinue
    $rows += [pscustomobject]@{
      PID = $id
      Name = $proc.Name
      WS_MB = [math]::Round($gp.WorkingSet64/1MB,1)
      Private_MB = [math]::Round($gp.PrivateMemorySize64/1MB,1)
      Cmd = if ($proc.CommandLine) { $proc.CommandLine.Substring(0,[Math]::Min(110,$proc.CommandLine.Length)) } else { '' }
    }
  }
}
$rows | Format-Table -AutoSize -Wrap
"TOTAL_WS_MB=" + [math]::Round(($rows | Measure-Object WS_MB -Sum).Sum,1)
"TOTAL_PRIVATE_MB=" + [math]::Round(($rows | Measure-Object Private_MB -Sum).Sum,1)
"PROC_COUNT=" + $rows.Count
foreach ($id in ($ids | Sort-Object -Descending)) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
Start-Sleep -Seconds 2
Get-Process -Name 'ComfyUI-XYZ-Web' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
