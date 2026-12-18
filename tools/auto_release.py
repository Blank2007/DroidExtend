# -*- coding: utf-8 -*-
"""One-command prerelease pipeline for DroidExtend beta backups.

The owner asked for automatic releases after each accepted stage, with three
identical warning lines at the top of every beta release body.  This script
orchestrates the mechanical parts; tools/release.py remains the only code that
commits, pushes, creates the GitHub release and uploads assets:

  1. optionally bump the current beta version (host, installer, Android,
     Rust workspace/Cargo.lock, Rust and Python tests that pin the version);
  2. run the gates (cargo fmt/clippy/test/xtask, release dx-app build, the
     Python suite with the built dx-app);
  3. build the APK, exe and installer (unless --no-build);
  4. call tools/release.py --prerelease (it enforces the 3-line beta warning);
  5. verify the published release through the GitHub API (prerelease flag,
     warning prefix, asset sizes/SHA256 present in the body, latest != this tag).

Only beta releases are handled here; stable releases still go through
tools/release.py directly.
"""
import argparse
import datetime
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
DIST = os.path.join(ROOT, "dist")
RUST = os.path.join(ROOT, "rust")
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import release  # noqa: E402  (tools/release.py)

try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
except Exception:
    pass


def from_root(path):
    """Resolve a user-supplied path against the repository root."""
    return path if os.path.isabs(path) else os.path.join(ROOT, path)


def say(msg):
    print(msg, flush=True)


def die(msg):
    say("ERROR: " + msg)
    sys.exit(1)


def read_text(path):
    with open(path, "r", encoding="utf-8", errors="replace") as f:
        return f.read()


def write_text(path, text):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


# ------------------------------------------------------------------- versions

def read_current_version():
    """Current host version from host/version.py."""
    m = re.search(r'^APP_VERSION\s*=\s*"([^"]+)"', read_text(release.VERSION_PY), re.M)
    if not m:
        raise RuntimeError("cannot read APP_VERSION from host/version.py")
    return m.group(1)


def read_manifest_code():
    """versionCode from android/AndroidManifest.xml."""
    m = re.search(r'versionCode="(\d+)"', read_text(release.MANIFEST))
    if not m:
        raise RuntimeError("cannot read versionCode from AndroidManifest.xml")
    return int(m.group(1))


def next_beta_version(version):
    """3.0.0-beta.3 -> 3.0.0-beta.4; only beta versions are accepted."""
    m = re.match(r'^(\d+\.\d+\.\d+)-beta\.(\d+)$', version or "")
    if not m:
        raise ValueError("not a beta version: %r" % (version,))
    return "%s-beta.%d" % (m.group(1), int(m.group(2)) + 1)


def read_stage_identity():
    """(stage, stage_name) from rust/dx-core/src/lib.rs."""
    text = read_text(os.path.join(RUST, "dx-core", "src", "lib.rs"))
    stage = re.search(r'STAGE:\s*u32\s*=\s*(\d+)', text)
    name = re.search(r'STAGE_NAME:\s*&str\s*=\s*"([^"]+)"', text)
    if not stage or not name:
        raise RuntimeError("cannot read STAGE/STAGE_NAME from dx-core/src/lib.rs")
    return int(stage.group(1)), name.group(1)


def _replace(path, old, new, expected=1, root=ROOT):
    text = read_text(path)
    count = text.count(old)
    if count != expected:
        raise RuntimeError("expected %d occurrence(s) of %r in %s, got %d"
                           % (expected, old, os.path.relpath(path, root), count))
    write_text(path, text.replace(old, new))


def bump_versions(current, target, root=ROOT, rust_dir=RUST):
    """Bump every place that pins the *current* beta version.

    Historical fixtures (older beta numbers in docs/tests) are deliberately
    left alone; the gates catch any reference this function does not know.
    Returns the list of edited files.
    """
    old_code = read_manifest_code()
    new_code = old_code + 1
    old_pre = current.split("-", 1)[1] if "-" in current else ""
    new_pre = target.split("-", 1)[1] if "-" in target else ""
    stage, stage_name = read_stage_identity()
    edited = []

    release.set_version(target)
    edited += ["host/version.py", "tools/installer/DroidExtend.iss",
               "android/AndroidManifest.xml"]

    cargo_toml = os.path.join(rust_dir, "Cargo.toml")
    _replace(cargo_toml, 'version = "%s"' % current, 'version = "%s"' % target)
    edited.append("rust/Cargo.toml")

    lock = os.path.join(rust_dir, "Cargo.lock")
    if os.path.isfile(lock):
        text = read_text(lock)
        old = 'version = "%s"' % current
        n = text.count(old)
        if n:
            write_text(lock, text.replace(old, 'version = "%s"' % target))
            edited.append("rust/Cargo.lock")

    version_rs = os.path.join(rust_dir, "dx-core", "src", "version.rs")
    _replace(version_rs, 'current, parse("%s")' % current, 'current, parse("%s")' % target)
    _replace(version_rs, 'current.pre, "%s"' % old_pre, 'current.pre, "%s"' % new_pre)
    edited.append("rust/dx-core/src/version.rs")

    stage1 = os.path.join(rust_dir, "dx-core", "tests", "stage1_contract.rs")
    _replace(stage1, 'dx_core::VERSION, "%s"' % current, 'dx_core::VERSION, "%s"' % target)
    _replace(stage1, 'Version::parse("%s").expect("parse current")' % current,
             'Version::parse("%s").expect("parse current")' % target)
    edited.append("rust/dx-core/tests/stage1_contract.rs")

    stage2 = os.path.join(rust_dir, "dx-device", "tests", "stage2_contract.rs")
    _replace(stage2, 'Some(%d), "dist/DroidExtend.apk versionCode"' % old_code,
             'Some(%d), "dist/DroidExtend.apk versionCode"' % new_code)
    _replace(stage2, 'Some("%s")' % current, 'Some("%s")' % target)
    edited.append("rust/dx-device/tests/stage2_contract.rs")

    apk_tests = os.path.join(rust_dir, "dx-device", "src", "apk", "tests.rs")
    old_ver = 'ver(Some(%d), Some("%s"))' % (old_code, current)
    new_ver = 'ver(Some(%d), Some("%s"))' % (new_code, target)
    text = read_text(apk_tests)
    n = text.count(old_ver)
    if n < 1:
        raise RuntimeError("expected at least one %r in %s" % (old_ver, apk_tests))
    write_text(apk_tests, text.replace(old_ver, new_ver))
    edited.append("rust/dx-device/src/apk/tests.rs")

    tests_dir = os.path.join(root, "tests")
    interop_settings = os.path.join(tests_dir, "test_rust_settings_interop.py")
    # Stage 10: the legacy Python host and its interop oracles were removed, so
    # these two test files no longer exist; only patch them when present.
    if os.path.isfile(interop_settings):
        text = read_text(interop_settings)
        fallback = re.compile(r'return "[^"]+", \d+, "[^"]+"')
        if len(fallback.findall(text)) != 1:
            raise RuntimeError("expected one fallback identity in tests/test_rust_settings_interop.py")
        write_text(interop_settings, fallback.sub(
            'return "%s", %d, "%s"' % (target, stage, stage_name), text, count=1))
        edited.append("tests/test_rust_settings_interop.py")

    interop_device = os.path.join(tests_dir, "test_rust_device_interop.py")
    if os.path.isfile(interop_device):
        _replace(interop_device,
                 '(host_apkver.read_apk_version(DIST_APKS[0]), (%d, "%s"))' % (old_code, current),
                 '(host_apkver.read_apk_version(DIST_APKS[0]), (%d, "%s"))' % (new_code, target))
        edited.append("tests/test_rust_device_interop.py")

    return edited


def stale_version_refs(version, root=ROOT):
    """Occurrences of *version* still present in Rust/Python sources and tests."""
    hits = []
    scan_dirs = [os.path.join(root, "rust"), os.path.join(root, "tests")]
    skip_parts = {"target", "dist", "__pycache__"}
    for base in scan_dirs:
        for dirpath, dirnames, filenames in os.walk(base):
            dirnames[:] = [d for d in dirnames if d not in skip_parts]
            for name in filenames:
                if not name.endswith((".rs", ".py")):
                    continue
                path = os.path.join(dirpath, name)
                for no, line in enumerate(read_text(path).splitlines(), 1):
                    if version in line:
                        rel = os.path.relpath(path, root).replace(os.sep, "/")
                        hits.append("%s:%d" % (rel, no))
    return hits


# ---------------------------------------------------------------------- gates

def _cargo_exe():
    found = shutil.which("cargo")
    if found:
        return found
    for cand in (
        os.path.join(os.path.expanduser("~"), ".cargo", "bin", "cargo.exe"),
        r"C:\Users\15530\.cargo\bin\cargo.exe",
    ):
        if os.path.isfile(cand):
            return cand
    die("cargo not found (add it to PATH)")


def _cargo_env():
    env = os.environ.copy()
    cargo = _cargo_exe()
    env["PATH"] = os.path.dirname(cargo) + os.pathsep + env.get("PATH", "")
    tmp = os.path.join(RUST, "target", "test-tmp")
    os.makedirs(tmp, exist_ok=True)
    env["TEMP"] = tmp
    env["TMP"] = tmp
    return env


def _run(cmd, cwd, env, label, timeout=2400):
    say("==> " + label)
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, timeout=timeout)
    out = (p.stdout or b"").decode("utf-8", "replace")
    err = (p.stderr or b"").decode("utf-8", "replace")
    if p.returncode != 0:
        say(out[-4000:])
        say(err[-4000:])
        raise RuntimeError("%s failed (exit %d)" % (label, p.returncode))
    tail = [ln for ln in (out + err).splitlines() if ln.strip()][-3:]
    for ln in tail:
        say("    " + ln)
    return out


def build_products():
    say("==> building APK, exe and installer")
    release.build_apk()
    release.build_exe()
    release.build_installer(read_current_version())


def verify_products():
    """Preflight checks for the artifacts release.py is about to upload."""
    ver = read_current_version()
    setup = os.path.join(DIST, "DroidExtend-Setup-%s.exe" % ver)
    if not os.path.isfile(setup):
        die("missing installer: %s (run without --no-build)" % setup)
    apk = os.path.join(DIST, "DroidExtend.apk")
    if not os.path.isfile(apk):
        die("missing APK: %s (run without --no-build)" % apk)
    # Stage 10: the host Python package is gone; the Rust GUI is staged as
    # dist/dx-app-<ver>.exe and the installer renames it to DroidExtend.exe.
    dxapp = os.path.join(DIST, "dx-app-%s.exe" % ver)
    if not os.path.isfile(dxapp):
        die("missing %s (run without --no-build)" % dxapp)


def run_python_suite():
    """Run the Python suite with a copy of dx-app outside the workspace."""
    src = os.path.join(RUST, "target", "release", "dx-app.exe")
    if not os.path.isfile(src):
        die("missing release dx-app: %s" % src)
    tmpdir = tempfile.mkdtemp(prefix="dx-auto-")
    exe = os.path.join(tmpdir, "dx-app.exe")
    shutil.copy2(src, exe)
    env = os.environ.copy()
    env["DX_APP_EXE"] = exe
    env["DX_APP_BIN"] = exe
    try:
        _run([sys.executable, "-B", "-m", "unittest", "discover", "-s", "tests", "-t", "."],
             ROOT, env, "python unittest discover")
    finally:
        shutil.rmtree(tmpdir, ignore_errors=True)


def run_gates(skip_build=False):
    """fmt, clippy, cargo test, xtask, release dx-app, products, Python.

    Building the APK happens before the Python suite because the interop tests
    read dist/DroidExtend.apk and expect the target version.
    """
    cargo = _cargo_exe()
    env = _cargo_env()
    _run([cargo, "fmt", "--all", "--", "--check"], RUST, env, "cargo fmt --check")
    _run([cargo, "clippy", "--workspace", "--all-targets", "--offline", "--", "-D", "warnings"],
         RUST, env, "cargo clippy -D warnings")
    _run([cargo, "test", "--workspace", "--all-targets", "--offline"], RUST, env,
         "cargo test --workspace --all-targets")
    _run([cargo, "run", "-q", "-p", "xtask", "--offline", "--", "check"], RUST, env,
         "cargo xtask check")
    _run([cargo, "build", "-p", "dx-app", "--release", "--offline"], RUST, env,
         "cargo build -p dx-app --release")
    if not skip_build:
        build_products()
    else:
        verify_products()
    run_python_suite()


# -------------------------------------------------------------------- release

def run_release(version, notes, assets, branch):
    cmd = [sys.executable, "-B", os.path.join(HERE, "release.py"), version,
           "--prerelease", "--branch", branch, "--notes", os.path.abspath(notes)]
    for asset in assets:
        cmd += ["--asset", os.path.abspath(asset)]
    say("==> tools/release.py " + version)
    p = subprocess.run(cmd, cwd=ROOT, env=os.environ.copy())
    if p.returncode != 0:
        raise RuntimeError("tools/release.py failed (exit %d)" % p.returncode)


def verify_release(version, assets):
    """Check the published prerelease through the GitHub API."""
    token, _ = release.read_token()
    tag = "v" + version
    st, rel = release.api("GET", release.API + "/releases/tags/" + tag, token)
    if st != 200:
        raise RuntimeError("release %s not found (HTTP %s): %s" % (tag, st, rel))
    if not rel.get("prerelease"):
        raise RuntimeError("release %s is not a prerelease" % tag)
    body = rel.get("body") or ""
    body_lines = body.splitlines()
    warnings = [release.BETA_WARNING] * release.BETA_WARNING_LINES
    if body_lines[:release.BETA_WARNING_LINES] != warnings:
        raise RuntimeError("release body does not start with %d beta warning lines"
                           % release.BETA_WARNING_LINES)
    by_name = {a["name"]: a for a in rel.get("assets", [])}
    checked = []
    for asset in assets:
        name = os.path.basename(asset)
        if name not in by_name:
            raise RuntimeError("asset missing on release: %s" % name)
        size = os.path.getsize(asset)
        if by_name[name].get("size") != size:
            raise RuntimeError("asset size mismatch for %s: %s != %d"
                               % (name, by_name[name].get("size"), size))
        digest = release.sha256(asset)
        if digest not in body:
            raise RuntimeError("checksum for %s missing from release body" % name)
        checked.append({"name": name, "size": size, "sha256": digest})
    latest = None
    st, latest_rel = release.api("GET", release.API + "/releases/latest", token)
    if st == 200:
        latest = latest_rel.get("tag_name")
        if latest == tag:
            raise RuntimeError("releases/latest must not point at prerelease %s" % tag)
    return {
        "url": rel.get("html_url"),
        "tag": tag,
        "prerelease": True,
        "warning_lines": release.BETA_WARNING_LINES,
        "assets": checked,
        "latest": latest,
        "target_commitish": rel.get("target_commitish"),
    }


# ------------------------------------------------------------------------ cli

def build_parser():
    ap = argparse.ArgumentParser(
        description="DroidExtend automatic beta prerelease: bump -> gates -> build -> release.py -> verify")
    ap.add_argument("version", nargs="?", help="target beta version, e.g. 3.0.0-beta.4")
    ap.add_argument("--next", action="store_true", help="use the next beta version")
    ap.add_argument("--notes", required=True, help="merged zh/en release notes")
    ap.add_argument("--asset", action="append", default=[], help="extra asset, repeatable")
    ap.add_argument("--branch", default="rust-rewrite", help="branch to push (default rust-rewrite)")
    ap.add_argument("--no-bump", action="store_true", help="do not automatically bump the version")
    ap.add_argument("--no-build", action="store_true", help="reuse existing APK/exe/installer")
    ap.add_argument("--skip-gates", action="store_true", help="skip cargo/Python gates (troubleshooting only)")
    ap.add_argument("--summary", help="verification JSON path (default dist/auto-release-<ver>.json)")
    ap.add_argument("--dry-run", action="store_true", help="print the plan only; change/publish nothing")
    return ap


def main(argv=None):
    args = build_parser().parse_args(argv)
    current = read_current_version()
    if args.next:
        try:
            target = next_beta_version(current)
        except ValueError as e:
            die(str(e))
    else:
        target = args.version or current
    if not release.is_beta_release(target):
        die("auto_release.py only handles beta versions; use tools/release.py for stable releases: %s" % target)
    if args.version and args.next:
        die("pass either a version or --next, not both")
    if target != current:
        if args.no_bump:
            die("current version is %s, target is %s, but --no-bump was given" % (current, target))
        if args.dry_run:
            say("would bump %s -> %s" % (current, target))
        else:
            edited = bump_versions(current, target)
            say("bumped %s -> %s (%d files)" % (current, target, len(edited)))
            for item in edited:
                say("  " + item)
    assets = [os.path.join(DIST, "DroidExtend-Setup-%s.exe" % target),
              os.path.join(DIST, "DroidExtend.apk")]
    extra_assets = [from_root(p) for p in args.asset]
    dxapp = os.path.join(DIST, "dx-app-%s.exe" % target)
    if os.path.isfile(dxapp) and all(os.path.basename(a) != os.path.basename(dxapp) for a in extra_assets):
        extra_assets.append(dxapp)
        say("including Rust binary asset: " + os.path.basename(dxapp))
    assets += extra_assets
    for asset in assets:
        if not args.dry_run and not os.path.isfile(asset):
            die("missing asset: %s" % asset)
    if args.dry_run:
        say("version: %s" % target)
        say("notes:   %s" % from_root(args.notes))
        for asset in assets:
            say("asset:   %s" % asset)
        say("branch:  %s" % args.branch)
        say("dry-run: nothing was changed or published")
        return 0
    notes = from_root(args.notes)
    if not os.path.isfile(notes):
        die("notes file not found: %s" % notes)
    if args.skip_gates:
        if not args.no_build:
            build_products()
        else:
            verify_products()
    else:
        run_gates(skip_build=args.no_build)
    # release.py always publishes the Setup exe + APK; pass only extra assets.
    run_release(target, notes, extra_assets, args.branch)
    result = verify_release(target, assets)
    result.update({
        "version": target,
        "checked_at": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
    })
    say("verified: %s (%d assets, warning lines=%d, latest=%s)"
        % (result["url"], len(result["assets"]), result["warning_lines"], result["latest"]))
    summary = args.summary or os.path.join(DIST, "auto-release-%s.json" % target)
    with open(summary, "w", encoding="utf-8", newline="\n") as f:
        json.dump(result, f, ensure_ascii=False, indent=2, sort_keys=True)
        f.write("\n")
    say("summary: " + summary)
    return 0


if __name__ == "__main__":
    sys.exit(main())
