@echo off
chcp 936 >nul
setlocal
cd /d "%~dp0"
title DroidExtend
if exist "%~dp0DroidExtend.exe" (
  start "" "%~dp0DroidExtend.exe" gui
  exit /b 0
)
echo DroidExtend.exe not found in this folder. Run the installer first.
pause
exit /b 1
