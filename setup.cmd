@echo off
rem Double-click this file to set up Ghostwrite (placeholder name).
rem It runs setup.ps1 from this folder. Add "uninstall" to remove Ghostwrite.
if /I "%~1"=="uninstall" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0setup.ps1" -Uninstall
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0setup.ps1"
)
pause
