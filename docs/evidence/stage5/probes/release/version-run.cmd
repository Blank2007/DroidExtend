@echo off
chcp 65001 >nul
"D:/dsh projects/droid-extend/dist/dx-app-3.0.0-beta.6.exe" --version --json > out.txt 2> err.txt
set RC=%ERRORLEVEL%
> rc.txt echo %RC%