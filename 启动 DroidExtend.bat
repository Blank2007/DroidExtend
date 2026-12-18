@echo off
chcp 936 >nul
setlocal
cd /d "%~dp0"
title DroidExtend
if exist "%~dp0DroidExtend.exe" (
  start "" "%~dp0DroidExtend.exe" gui
  exit /b 0
)
echo DroidExtend.exe not found in this folder.
echo Run the installer, or build first: python tools\release.py --build
pause
exit /b 1