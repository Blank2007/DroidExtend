# Notes for whoever works on this repository next

This file is for humans and AI coding agents alike. It records the rules and the
hard-won facts that are not obvious from the source.

## Documentation language

**Every new document, change log, release note, README or comment-style
explanation must exist in English as well.** This is a standing instruction from
the project owner and it applies to anything written from now on.

* Code comments are the exception. They stay as they are — do not spend effort
  translating comments inside `.py` / `.java` sources.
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

## Layout

```
host/       the Windows side — Python; the interface is host/webui/ (pywebview plus the
            HTML/CSS in host/webui/web), shipped inside the exe with WebView2 and .NET
android/    the phone side — plain Java, no Gradle; android/build.py drives aapt2/javac/d8
tools/      dev scripts, plus the bundled ffmpeg / adb / Android SDK / display driver
assets/     the intro artwork (SVG source + PNG exports, one per language) + donate QR codes
dist/       build output (not tracked)
```

`host/app.py` is the pre-2.4.2 Tkinter interface. It is kept for reference and still
compiles, but nothing starts it: the program launches `host/webui/main.py`.

## Building and releasing

```powershell
# phone side only (needs the bundled SDK)
python android\build.py

# rebuild the three products at a version: APK, exe + _internal, installer
python -c "import sys; sys.path.insert(0, 'tools'); import release; release.set_version('2.4.7'); release.build_apk(); release.build_exe(); release.build_installer('2.4.7')"

# then commit + tag + push + create the GitHub release + upload the two assets
$env:GIT_EXE = '<path to git.exe>'                 # git is not on PATH on the author's machine
$env:DX_UPLOAD_PROXY = 'http://127.0.0.1:7897'     # only when the direct upload route is down
python tools\release.py 2.4.7 --notes dist\notes-2.4.7.release.md
```

`--build` exists and re-runs the same three build functions, but the usual order is
build first, look at the exe by hand, then release.  `release.py` does not rebuild
anything unless asked, so a stale `dist\` will be published if nobody rebuilt it.
The notes file is the merged one (Chinese, `---`, English); it becomes the body as-is.

**Beta warning (user rule, m53737).** Every beta/prerelease release body must start
with exactly three identical lines:

```
⚠️极度不建议更新该beta版
⚠️极度不建议更新该beta版
⚠️极度不建议更新该beta版
```

`release.py` enforces this for any version containing `beta` or with `--prerelease`:
it strips leading blank/warning lines, prepends the three lines, and skips them when
deriving the commit subject. Notes files should not contain the warning lines
themselves.

**Automated beta prerelease.** `python tools\auto_release.py [version|--next] --notes
<notes> [--asset ...]` runs bump (unless the target already matches), fmt/clippy/test/
xtask, a release `dx-app` build, the three product builds, the Python suite, then
`tools\release.py --prerelease` (the only code that commits, pushes, tags and
publishes), and finally verifies the release via the API (prerelease flag, the
three warning lines, asset sizes/SHA256, `latest` not the new tag). `--dry-run`
plans only; `--skip-gates` and `--no-build` exist for recovery. Stable releases keep
using `tools\release.py` directly (no three-line warning).

`tools/release.py` reads the GitHub token from `$GITHUB_TOKEN`, then
`%USERPROFILE%\.config\droidextend\github.token`. It never writes the token to
disk or into `.git/config`.

Two network traps on the author's machine, both already handled in the script but
worth knowing:

* `git push` needs `http.proxy` **and** `http.sslbackend=openssl` (schannel fails
  the handshake here).  Pushing from a plain `git push origin main` can also stall
  for minutes on the credential helper; the script pushes to a one-shot
  token-in-URL remote instead, which returns immediately.
* `urllib.request.getproxies()` reads the **registry** proxy, so uploading a
  35 MB installer through the default opener dies with `[Errno 10054]`. The
  script uses an explicit no-proxy opener. Downloads work fine either way.

**What the release body contains.** Only versions that have **no release page of
their own yet**, plus the one being published. If 1.6.4 was released, then the
1.6.5 body starts at 1.6.5 -- do not re-integrate 1.6.0-1.6.4 into it, they are
already written down and linked from the v1.6.4 page. (Getting this wrong once
produced a 24 k-character body that repeated six already-published sections.)

Also: `release.py` appends its own `### 校验` table to the notes. If the notes
file already has a `## 校验` section, the page ends up with two -- PATCH the
release body back to the file's own text afterwards.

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
`MAX_TARGET_MODES = 90` in `host/vdd.py`, and `tools/vdd_install.ps1` resets an
over-large file back to the shipped one. Ship the same table you grow.

## Facts worth not re-deriving

* The USB link, not the software, is the usual bandwidth ceiling. A charge-only
  cable measures ~13 Mbps; a normal data cable ~150 Mbps; USB 3 ~600 Mbps.
* Reading the capture process with `p.stdout.read(n)` adds ~100 ms of latency,
  because Python's buffered reader waits for a full 64 KB. Use
  `os.read(p.stdout.fileno(), n)`.
* `ddagrab` identifies displays by DXGI **output index**, and resolution is not an
  identity — a laptop panel and the virtual display are frequently both
  `1920x1080`. Screen detection therefore matches by size, then compares a
  thumbnail pixel by pixel, and falls back to `gdigrab` rather than guessing an
  index.
* Stopping must remove the virtual display from the desktop via
  `SetDisplayConfig(SDC_USE_SUPPLIED_DISPLAY_CONFIG)`, not merely reset its
  resolution.
