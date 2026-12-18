@echo off
chcp 65001 >nul
cd /d "D:\dsh projects\droid-extend"
"rust\target\debug\dx-app.exe" session run --capture auto --root "rust\target\tmp\stage5-e2e\fake-root" --width 1280 --height 720 --fps 30 --bitrate 20 --quality 20 --port 27183 --duration 26 --trace "D:\dsh projects\droid-extend\rust\target\tmp\stage5-e2e\lead-fallback-session2\trace.jsonl" --json --quiet --no-log > "D:\dsh projects\droid-extend\rust\target\tmp\stage5-e2e\lead-fallback-session2\out.json" 2> "D:\dsh projects\droid-extend\rust\target\tmp\stage5-e2e\lead-fallback-session2\err.txt"
set RC=%ERRORLEVEL%
> "D:\dsh projects\droid-extend\rust\target\tmp\stage5-e2e\lead-fallback-session2\rc.txt" echo %RC%
