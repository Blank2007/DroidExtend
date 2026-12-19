@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"
title DroidExtend

where cargo >nul 2>nul
if errorlevel 1 (
  echo   找不到 cargo，请先安装 Rust 工具链（rustup）：https://rustup.rs/
  pause
  exit /b 1
)

cargo run --offline --manifest-path "%~dp0rust\Cargo.toml" -p xtask -- build apk %*
if errorlevel 1 (
  echo.
  echo 构建失败。
  pause
  exit /b 1
)
echo.
echo 输出： dist\DroidExtend.apk
pause
