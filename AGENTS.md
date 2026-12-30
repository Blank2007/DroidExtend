# Notes for whoever works on this repository next

This file is for humans and AI coding agents alike. It records the rules and the
hard-won facts that are not obvious from the source.

## Documentation language

**Every new document, change log, release note, README or comment-style
explanation must exist in English as well.** This is a standing instruction from
the project owner and it applies to anything written from now on.

* Code comments are the exception. They stay as they are — do not spend effort
  translating comments inside source files.
* The app's own UI is Chinese-only. Where an English document quotes a UI label
  or message, keep the Chinese and add the English meaning in parentheses:
  `` `停止` (Stop) ``, `` `开始投屏` (Start casting) ``.
* Chinese-only companion files (`开发日志.md`, `第三方组件许可.txt`,
  `安装虚拟显示器驱动.bat`, …) keep their Chinese filenames; add `(Chinese)`
  after the name when an English document links to them.

Where the English version lives:

| Chinese | English |
| --- | --- |
| `README.md` | `README.en.md` |
| `开发日志.md` | `CHANGELOG.en.md` |

The remaining docs under `.github/`, plus `NOTICE`, `.gitignore`,
`第三方组件许可.txt` and the comments in `tools/installer/DroidExtend.iss`, carry
both languages inline: the Chinese is kept and the English follows it directly.

## Language preference

**Prefer Rust for new code.** (User rule, m13272: "尽量使用rust语言".) Anything
that can reasonably be written in Rust — build tooling, the engine, helpers that
touch the device or the OS — should be written in Rust rather than PowerShell,
batch, JavaScript or another language. The embedded frontend
(`rust/dx-shell/web/*.js`) and the Inno Setup script are the existing exceptions;
keep them working, but do not start new logic there when a Rust home exists.

## Layout

```
rust/       the Rust workspace — dx-core … dx-app, dx-shell (WebView2 GUI with the
            embedded frontend) and xtask, the single build/version/release entry point
android/    the phone side — plain Java, no Gradle; built by `cargo xtask build apk`
            (aapt2 / javac / D8 / zipalign / apksigner)
tools/      bundled binaries (ffmpeg, adb, Android SDK, VDD, nefcon), the PowerShell /
            cmd display-driver scripts, the Inno Setup script and toolchain manifests
assets/     the intro artwork (SVG source + PNG exports, one per language) + donate QR codes
tests/      fixtures shared with Rust tests (protocol vectors, settings-2.4.9.json)
dist/       build output (not tracked)
```

Python is gone from the repository: the runtime never needed it, and stage 11
moved the build/release/version tooling into `xtask`. There is no `host/` and no
`android/build.py` any more.

## Building and releasing

`rust/Cargo.toml` (`[workspace.package] version`) is the single version source;
`dx-core::VERSION` is compiled from it. `cargo xtask verify-version` checks every
other version literal (24 of them: `Cargo.lock`, contract tests, AndroidManifest,
the installer script).

Run `xtask` from `rust/` through the alias (`cargo xtask <cmd>`), or from the repo
root with `cargo run --manifest-path rust\Cargo.toml -p xtask -- <cmd>`:

```powershell
# static gates
cargo xtask check                 # verify-version + cargo test --workspace --offline
cargo xtask verify-version
cargo xtask hash <file> [--json]
cargo xtask build-info [--json] [path]

# build products into dist/ (no Python needed)
cargo xtask build apk             # dist/DroidExtend.apk: JVM tests + aapt2/javac/D8/zipalign/apksigner
cargo xtask build exe             # dist/dx-app-<version>.exe: cargo build --release -p dx-app
cargo xtask build installer       # dist/DroidExtend-Setup-<version>.exe: Inno Setup 6
cargo xtask build all
# add --dry-run to print the plan without writing anything; --json for machine-readable output

# version bump (updates Cargo.toml, Cargo.lock, ISS, AndroidManifest versionName + versionCode,
# contract-test literals; versionCode increments only when the version string changes)
cargo xtask bump patch            # or minor | major
cargo xtask set-version 3.0.1

# publish: commit + annotated tag + push + GitHub release + asset upload + checksum table + API verify
$env:GIT_EXE = '<path to git.exe>'                # git is not on PATH on the author's machine
$env:DX_UPLOAD_PROXY = 'http://127.0.0.1:7897'    # only when the direct upload route is down
cargo xtask release 3.0.1 --notes dist\notes-3.0.1.release.md
```

`build` needs the bundled Android SDK/JDK for APK, Rust 1.100.1 for exe and Inno
Setup 6.7.3 (`DX_ISCC` overrides the compiler path) for the installer. `release`
does not rebuild anything unless asked: build first, look at the exe by hand, then
release, otherwise a stale `dist\` gets published. The notes file is the merged
one (Chinese, `---`, English); it becomes the release body as-is, except that the
release command appends its `### 校验` checksum table at the end (it skips the
table if the notes already contain a `## 校验` / `### 校验` heading).

**Beta warning (user rule, m53737).** Every beta/prerelease release body must start
with exactly three identical lines:

```
⚠️极度不建议更新该beta版
⚠️极度不建议更新该beta版
⚠️极度不建议更新该beta版
```

`release` enforces this for any version containing `beta` or with `--prerelease`: it
strips leading blank/warning lines, prepends the three lines, and skips them when
deriving the commit subject. Notes files should not contain the warning lines
themselves.

**Automated beta prerelease.** `cargo xtask auto-release [version|--next] --notes
<notes> [--asset ...]` bumps the version (unless the target already matches), runs
fmt / clippy / build apk+exe+installer / cargo test / xtask check / product
verification, then `xtask release --prerelease`, and finally verifies the release
through the API (prerelease flag, the three warning lines, asset sizes/SHA256,
`latest` not the new tag). `--dry-run` plans only; `--skip-gates` and `--no-build`
exist for recovery. Stable releases use `cargo xtask release` directly (no
three-line warning).

**All future releases are prereleases (user rule, m03986).** Every release from now
on is published as a GitHub prerelease: use
`cargo xtask release <version> --prerelease --notes <notes>` (or `auto-release`,
which already passes `--prerelease`). Do not publish a new non-prerelease release
unless the user explicitly asks for a stable one. `--prerelease` still prepends the
three beta-warning lines and keeps `releases/latest` pointing at the last stable
release.

`xtask release` reads the GitHub token from `$GITHUB_TOKEN`, then
`%USERPROFILE%\.config\droidextend\github.token`, then
`%LOCALAPPDATA%\DroidExtend\github.token`. It never writes the token to disk or
into `.git/config`.

Two network traps on the author's machine, both already handled in the script but
worth knowing:

* `git push` needs `http.proxy` **and** `http.sslbackend=openssl` (schannel fails
  the handshake here). Pushing from a plain `git push origin main` can also stall
  for minutes on the credential helper; `xtask release` pushes to a one-shot
  token-in-URL remote instead, which returns immediately.
* Uploading through the system proxy can die with `[Errno 10054]`; `xtask release`
  talks to `api.github.com` / `uploads.github.com` directly by default and only
  goes through `DX_UPLOAD_PROXY` when that variable is set. Downloads work fine
  either way.

**What the release body contains.** Only versions that have **no release page of
their own yet**, plus the one being published. If 1.6.4 was released, then the
1.6.5 body starts at 1.6.5 -- do not re-integrate 1.6.0-1.6.4 into it, they are
already written down and linked from the v1.6.4 page. (Getting this wrong once
produced a 24 k-character body that repeated six already-published sections.)

### Release notes (更新日志规范)

User rules from the 3.5.0 release (m27506, m27515, m27574): release notes are
short, use Markdown properly, and say what was **fixed / improved relative to the
previous release**.

* **Compare against the right baseline.** A stable release compares with the last
  stable release (`releases/latest` at that moment, e.g. 3.5.0 vs 3.4.0). A beta
  compares with the previous beta of the same line. Check the old tag before
  writing a bullet (`git show v3.4.0:...`, `git diff v3.4.0..HEAD`): a bug that
  was introduced and fixed inside the same beta cycle (wireless-reconnect black
  screen, HUD fps on a 120 Hz screen, …) must **not** appear as a "Fix" — a
  3.4.0 user never had it. Omit beta-internal regressions entirely.
* **Structure** (Chinese and English halves in the same order):

  ```markdown
  # DroidExtend <version> 正式版

  <one-sentence summary of the release>

  ## 新增
  - **<feature>**：<what it does and how to use it, in user-visible terms>

  ## 优化
  - <what became better>

  ## 修复
  - <what was wrong, and what happens now>

  **版本**：<version> / versionCode <n>。<one line about upgrading>

  ---

  # DroidExtend <version> — <English title>

  <summary>

  ## New
  ...
  ## Improvements
  ...
  ## Fixes
  ...
  ```

  A beta body keeps the three ⚠️ warning lines from the beta rule above instead
  of the stable header. Use `##` section headings without numbers, one bullet per
  change with a **bold lead-in label**, and inline code only for literal input
  values, paths or keys (e.g. `192.168.1.5:27185`). Put `---` between the Chinese
  and English halves. Do not hand-write the checksum table (`### 校验`) —
  `xtask release` appends it.
* **Keep it short and user-facing.** No internal function names, file lists, test
  counts or engineering section in the release body — those belong in
  `开发日志.md` / `CHANGELOG.en.md`. Write "安装更新不再卡在「正在关闭应用程序」
  约 30 秒", not "Inno Setup CloseApplications=force". Aim at roughly the size of
  the 3.5.0 notes (about 4 KB per language), not the 25 KB of the first beta note.
* **Where it lives.** `dist\notes-<version>.release.md` (untracked) is the merged
  body: Chinese, `---`, English. Keep both halves in sync line by line.

## Two things that will waste your afternoon

**1. Do not run an executable or an installer from inside the workspace.** The
AI session's sandbox refuses display-configuration changes for processes whose
image path is under the workspace: `ChangeDisplaySettingsEx` returns `-1` and
`SetDisplayConfig` returns `5`, while the identical binary copied to `D:\` or
`C:\Windows\Temp` returns `0`. `Start-Process -Wait` on an installer launched from
the workspace hangs forever and never returns. Copy the file somewhere outside
first. This is a sandbox artefact, not a bug in the code.

**2. The virtual display driver has a hard ceiling on how many target modes you
can declare.** `C:\VirtualDisplayDriver\vdd_settings.xml` is
`<resolution>` rows × `<g_refresh_rate>` values. Past roughly 100 combinations
the driver's fixed-size input buffer overflows: adapter start-up "succeeds", the
monitor object is created, and then `IddCxMonitorArrival` returns
`-1073741637` (`0xC00000BB`, `STATUS_NOT_SUPPORTED`) with

```
[ERROR] Failed to report monitor arrival. Status: -1073741637
```

in `C:\VirtualDisplayDriver\Logs\`. The display then never appears on the desktop
and every `attach` fails. Upstream: VirtualDrivers/Virtual-Display-Driver issue
#254 (108 combinations fail, 96 work). This project's ceiling is
`MAX_TARGET_MODES = 90` in `rust/dx-display/src/xml.rs`, and `tools/vdd_install.ps1`
resets an over-large file back to the shipped one. Ship the same table you grow.

## Facts worth not re-deriving

* The USB link, not the software, is the usual bandwidth ceiling. A charge-only
  cable measures ~13 Mbps; a normal data cable ~150 Mbps; USB 3 ~600 Mbps.
* `dx-media` keeps a bounded capture queue (`MAX_QUEUE = 6`): the capture reader
  blocks on backpressure instead of buffering frames. Unbounded buffering adds
  hundreds of milliseconds of latency and makes the phone drop frames.
* `ddagrab` identifies displays by DXGI **output index**, and resolution is not an
  identity — a laptop panel and the virtual display are frequently both
  `1920x1080`. Screen detection therefore matches by size, then compares a
  thumbnail pixel by pixel, and falls back to `gdigrab` rather than guessing an
  index.
* Stopping must remove the virtual display from the desktop via
  `SetDisplayConfig(SDC_USE_SUPPLIED_DISPLAY_CONFIG)`, not merely reset its
  resolution.
* CI runners default to an English locale. GUI/CLI tests that assert Chinese log
  lines or Chinese document bodies must pin the language explicitly
  (`set_language(&mut backend, "zh")`), and `DX_SYSTEM_LANG=zh|en` overrides
  system-language detection when testing by hand.
* `dist/DroidExtend.apk` is an oracle for two Rust contract tests: when it exists,
  `dx-device` asserts its versionCode/versionName. After a version bump, build the
  new APK before running `cargo test`, or those tests fail against the stale APK.
