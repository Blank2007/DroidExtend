@echo off
chcp 65001 >nul
set "EXE=D:\dsh projects\droid-extend\rust\target\debug\dx-app.exe"
set "ROOT=D:\dsh projects\droid-extend\rust\target\tmp\stage5-e2e\fake-root"
set "OUT=D:\dsh projects\droid-extend\rust\target\tmp\stage5-e2e\lead-fallback2"
"%EXE%" media capture --backend auto --root "%ROOT%" --width 1280 --height 720 --fps 30 --duration 4 --trace "%OUT%\trace.jsonl" --json > "%OUT%\out.json" 2> "%OUT%\err.txt"
set RC=%ERRORLEVEL%
> "%OUT%\rc.txt" echo %RC%