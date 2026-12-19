@echo off
setlocal
cd /d "D:\dsh projects\droid-extend\rust"
if not exist "D:\probe_test\stage11-gates" mkdir "D:\probe_test\stage11-gates"
if exist "D:\probe_test\stage11-gates\exitcodes.txt" del "D:\probe_test\stage11-gates\exitcodes.txt"
cargo fmt --all -- --check > "D:\probe_test\stage11-gates\fmt.txt" 2>&1
echo fmt=%ERRORLEVEL%>> "D:\probe_test\stage11-gates\exitcodes.txt"
cargo clippy --workspace --all-targets --offline -- -D warnings > "D:\probe_test\stage11-gates\clippy.txt" 2>&1
echo clippy=%ERRORLEVEL%>> "D:\probe_test\stage11-gates\exitcodes.txt"
cargo test --workspace --all-targets --offline > "D:\probe_test\stage11-gates\cargo-test.txt" 2>&1
echo cargo-test=%ERRORLEVEL%>> "D:\probe_test\stage11-gates\exitcodes.txt"
cargo run -q -p xtask --offline -- check > "D:\probe_test\stage11-gates\xtask-check.txt" 2>&1
echo xtask-check=%ERRORLEVEL%>> "D:\probe_test\stage11-gates\exitcodes.txt"
cargo run -q -p xtask --offline -- verify-version > "D:\probe_test\stage11-gates\verify-version.txt" 2>&1
echo verify-version=%ERRORLEVEL%>> "D:\probe_test\stage11-gates\exitcodes.txt"
echo done