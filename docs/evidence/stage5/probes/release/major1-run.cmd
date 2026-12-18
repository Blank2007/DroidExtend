@echo off
chcp 65001 >nul
"D:/dsh projects/droid-extend/dist/dx-app-3.0.0-beta.6.exe" session run --capture native --width 1280 --height 720 --fps 30 --duration 8 --json --root "D:/dsh projects/droid-extend/rust/target/tmp/stage5-e2e/fake-root" --port 0 --trace trace-major1.jsonl --no-log > out.txt 2> err.txt
set RC=%ERRORLEVEL%
> rc.txt echo %RC%