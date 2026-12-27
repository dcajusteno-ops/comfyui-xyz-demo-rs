@echo off
chcp 65001 >nul
rem 启动 Rust 版单文件 exe（构建方式见 scripts\build-exe.ps1）
rem 桌面窗口模式固定用 9123 端口（与 dev 的 9999 互不干扰，界面状态不会丢）。
rem 原生界面（egui + glow/OpenGL），不再依赖 WebView2。
rem 可选参数 [端口] 仅对 --web 浏览器模式生效：run-exe.bat 10000 --web
rem 回滚：源项目 F:\demo\comfyui-xyz-demo\ComfyUI-XYZ-Web.exe 为 Go 版原样保留，直接运行即可切回（data\ 格式互通）。
cd /d "%~dp0"
if not exist "ComfyUI-XYZ-Web.exe" (
  echo [提示] 未找到 ComfyUI-XYZ-Web.exe，请先执行：
  echo   powershell -ExecutionPolicy Bypass -File scripts\build-exe.ps1
  echo （需要 Rust 工具链）
  pause
  exit /b 1
)
set "FIRST=%~1"
if not "%FIRST%"=="" (
  echo %FIRST%| findstr /r "^[0-9][0-9]*$" >nul
  if not errorlevel 1 set "PORT=%FIRST%"
)
echo 正在启动 ComfyUI-XYZ-Web（原生桌面窗口，关窗即退出）...
ComfyUI-XYZ-Web.exe %*
