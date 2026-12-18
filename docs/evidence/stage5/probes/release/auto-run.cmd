@echo off
chcp 65001 >nul
"D:/dsh projects/droid-extend/dist/dx-app-3.0.0-beta.6.exe" session run --capture auto --width 1280 --height 720 --fps 30 --bitrate 20 --quality 20 --port 0 --duration 12 --json --root "D:/dsh projects/droid-extend/rust/target/tmp/stage5-e2e/fake-root" --trace trace-auto.jsonl --no-log --quiet > out.txt 2> err.txt
set RC=%ERRORLEVEL%
> rc.txt echo %RC%