# Stage 9 implementation report / 阶段 9 实施报告

> Worktree: stage9-packaging (D:\probe_test\droid-extend-s9), based on d6e7d25. No commit. / 工作树 stage9-packaging，基于 d6e7d25，未提交。

## 1. Delivered / 已交付

- **xtask (Rust, no new crates)**: `verify-version` checks 28 version literals across host/version.py, installer ISS, AndroidManifest (versionName+versionCode), rust/Cargo.toml, 11 Cargo.lock workspace packages, dx-core version.rs assertion + pre tag, stage1/stage2 contract tests, dx-device apk tests, and the two Python interop tests. `hash <path>... [--json]` uses a self-contained FIPS 180-4 SHA-256. `build-info [--out FILE]` writes version/stage/stage_name/version_code/git_commit/files JSON, resolving paths and `--out` against `repo_root()` so it works from the `rust/` working directory (MAJOR-1 fix). `build <apk|exe|installer|all> [--dry-run] [--json]` plans or invokes the existing builders (python android/build.py, release.build_exe(), ISCC) with input existence checks. `release --dry-run --notes FILE [--version X] [--prerelease]` prints the release plan only. `check` now runs verify-version first and fails on drift.
- **xtask 中文**: 新增 verify-version / hash / build-info / build / release 五个子命令，全部零新依赖、可 --offline 构建；`xtask check` 先校验版本一致性再跑测试。
- **Installer (tools/installer/DroidExtend.iss)**: default uninstall now keeps all user data (settings, logs, updates, diagnostics, cursor profile, data_dir.txt, %LOCALAPPDATA%\DroidExtend) and only removes regenerable scratch (_runtime, tmp, tools\tmp); the old `{app}\*` catch-all is gone. [Code] removes autostart entries (HKCU Run value "DroidExtend" + scheduled task "DroidExtend") **on uninstall only** (`usUninstall`); upgrade only runs `taskkill` in `PrepareToInstall` and does not clear autostart (same install directory, existing entry still valid). `/DELETEUSERDATA` (or =1) opts into removing user data, but never deletes `github.token` and never touches %USERPROFILE%\.config\droidextend or %DROIDEXTEND_HOME%. ConfirmUninstall text updated (cn/en).
- **安装器中文**：默认卸载保留全部用户数据，仅清 _runtime、tmp、tools\tmp；[Code] 仅在卸载时清理 HKCU Run 与计划任务自启（升级 PrepareToInstall 只 taskkill，不清自启）；新增 /DELETEUSERDATA 才删用户数据且绝不删 github.token；确认卸载文案中英同步。
- **android/build.py**: removed keytool -genkeypair auto-generation; missing keystore now exits with an actionable error (points to android/droidextend.keystore, DX_KEYSTORE/DX_KS_PASS/DX_KS_ALIAS and --debug).
- **CI (.github/workflows/rust.yml)**: triggers on version sources; adds required step `xtask version, consistency check and hash` (version, verify-version, hash --json, and `build-info --json rust/Cargo.toml` from `rust/` as a cwd regression guard); new required Python step (`python -m unittest tests.test_stage9_packaging -v`); separate `continue-on-error` informational dry-run step for build apk/exe/installer and release --dry-run; the final step runs only `xtask check` (renamed, duplicate `version` removed). ci.yml untouched.
- **tools/toolchain.lock.json (new)**: pinned Rust 1.100.1 MSVC, Android build-tools 34.0.0 / platform android-34 / R8 9.5.23, Inno Setup 6.7.3, Python 3.14.7, and SHA-256 of available toolchain artifacts (r8 jar, aapt2, android.jar, vdd zips; ISCC observed hash informational).
- **tests/test_stage9_packaging.py (new)**: 15 static checks for ISS policy, build.py keystore guard, xtask commands/check wiring, and CI workflow.
- **Evidence** in docs/evidence/stage9/ (16 files): xtask-version, verify-version, hash, build-info.json, xtask-build-info, xtask-check-full, build-dry-run, release-dry-run, tests, clippy, fmt, python-tests, iscc-compile, verifier-report.md (24,123 B, PASS), lead-addendum.md, report.md.

## 2. Verification results / 验证结果 (local, no UAC, no build executed)

- `cargo test -p xtask --offline`: **35 passed** (incl. zero-side-effect snapshot tests for build/release dry-run, 28-literal fixture, drift reporting, SHA-256 vectors, and the new CLI cwd-level `build_info_from_rust_workspace_cwd_uses_repo_root`).
- `cargo clippy -p xtask --all-targets --offline -- -D warnings`: exit 0. `cargo fmt -p xtask -- --check`: exit 0.
- `xtask verify-version`: `version check: PASS (3.0.0-beta.7, versionCode 72, 28 literals checked)` exit 0.
- `xtask build-info --out ../../docs/evidence/stage9/build-info.json rust/Cargo.toml tools/toolchain.lock.json`, run from `rust/`: exit 0, `version_code: 72`, `stage: 6`, `stage_name: "input-touch"`, two file digests (`build-info.json`, `xtask-build-info.txt`).
- `cargo run -q -p xtask --offline -- check` (run locally after the fix): exit 0, `Result: PASS - 36 suites; 1193 passed; 0 failed; 0 ignored` (`xtask-check-full.txt`).
- `xtask hash rust/Cargo.toml tools/toolchain.lock.json --json`: exit 0 (Cargo.toml sha256 34ae7f17...35e9; lock 71aab33d...875d).
- `xtask build apk --dry-run`: exit 1, `inputs: 9 checked, 7 missing` (gitignored keystore + SDK absent in this worktree), zero files written; `exe --dry-run`: exit 0 (4/4 inputs); `installer --dry-run`: exit 1 (9/23 missing: DroidExtend.exe, _internal, ffmpeg, adb, nefcon, vdd25, apk).
- `xtask release --dry-run --notes dist\notes-3.0.0-beta.7.release.md --version 3.0.0-beta.8`: exit 0, notes missing warning + version-mismatch note.
- `python -m unittest tests.test_stage9_packaging`: **15 tests OK**.
- **ISCC compile PASS**: Inno Setup 6.7.3 compiled the modified ISS (with #define P redirected to the main tree and OutputDir to tools/tmp/stage9-impl/iscc-out) in 17.4 s -> DroidExtend-Setup-3.0.0-beta.7.exe (41,530,777 B). Only the pre-existing PrivilegesRequired=admin vs localappdata warning remains.

## 3. Files changed / 改动文件

- M rust/xtask/src/main.rs (~2,666 lines, 35 tests)
- M tools/installer/DroidExtend.iss (+152/-33)
- M android/build.py (+24)
- M .github/workflows/rust.yml (+38/-2)
- A tools/toolchain.lock.json, tests/test_stage9_packaging.py, docs/evidence/stage9/**
- Scratch only under tools/tmp/stage9-impl/** (not for merge).

## 4. UNVERIFIED / 未验证边界

- Real build of APK/EXE/installer in this worktree (no JDK/SDK/keystore/dist assets; build.py guard itself only static-tested; py_compile OK).
- Real UAC install / upgrade over 2.4.9 / uninstall with and without /DELETEUSERDATA / registry & scheduled-task behavior at runtime — requires admin interactive session; UNVERIFIED.
- Real update download/handoff/receipt/cancel/rollback in Rust (dx-update remains scaffold, stage 9 later milestone).
- CI workflow steps were not executed on a GitHub runner (static tests only). Full-hash enforcement / toolchain.lock verification not wired into xtask check yet (only the static/CI hash step).
- Independent verifier re-ran on the fixed frozen object: **PASS** within the local verifiable boundary, no open BLOCKER/MAJOR (`verifier-report.md`, 24,123 B, SHA-256 `88c9be011bc57d9632e73d645d1c0db35596d44723e568f31f272721780e7bee`; first pass FAIL with MAJOR-1 only, now fixed and closed). Open MINOR-2 (toolchain lock hashes not auto-enforced), MINOR-3 (citation figures) and OBS-7/8 are recorded in `lead-addendum.md`; the verifier report itself was not edited.
- Old release.py / auto_release.py were not run (per instructions).

## 5. Risks / 风险

- `/DELETEUSERDATA` Pascal code compiled but runtime path (FindFirst wildcard, LocalDir/token branch) untested on a real uninstall.
- Default uninstall keeps files in {app}; the directory may remain with user data by design (ADR-005/013). Documented in ConfirmUninstall.
- CI dry-run step is informational because a clean runner lacks gitignored inputs.

## 6. Next / 后续

- Run xtask build apk/exe/installer on a machine/worktree with SDK/JDK/keystore/assets and publish hash manifest.
- Real UAC / upgrade / uninstall evidence in an isolated admin VM; wire update receipt/cancel/rollback (dx-update) in the next stage 9 milestone.