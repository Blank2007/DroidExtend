"""One-command release pipeline for DroidExtend.

    python tools/release.py --bump patch --notes dist/notes-2.4.7.release.md
    python tools/release.py 2.4.7 --notes dist/notes-2.4.7.release.md
    python tools/release.py 2.4.7 --build        # rebuild APK + exe + installer first
    python tools/release.py 3.0.0-beta.1 --prerelease --branch rust-rewrite \
           --asset dist/Stage0-AcceptanceReport-zh.md --asset dist/Stage0-Evidence.zip

The notes file is the merged one: the Chinese section, a line with three hyphens,
then the English section.  It becomes the release body as-is.

Every beta / prerelease body must start with three identical warning lines:

    ⚠️极度不建议更新该beta版
    ⚠️极度不建议更新该beta版
    ⚠️极度不建议更新该beta版

The script enforces that prefix on the release body (and on the commit message
body) for --prerelease or any version containing "beta"; the commit subject is
taken from the first non-warning heading instead.

The whole loop, in order:

    1. write the new version into host/version.py and tools/installer/DroidExtend.iss
    2. (--build) rebuild dist/DroidExtend.apk, DroidExtend.exe + _internal, the installer
    3. commit everything, tag vX.Y.Z (annotated)
    4. push the current branch (or --branch) + the tag over HTTPS using the stored token
    5. create the GitHub release, with the SHA256 of every asset in the body
    6. upload the installer and the APK, plus any extra --asset files

Two things this script knows that are easy to get wrong by hand:

  * git needs the local proxy (http.proxy is already in .git/config) and
    http.sslBackend=openssl, because the Windows schannel backend fails the
    handshake through it.
  * uploads.github.com must be reached DIRECTLY.  Pushing a 36 MB installer
    through the Clash proxy dies with "Send failure: Connection was reset";
    direct it takes seconds.  When the direct route is down, set
    DX_UPLOAD_PROXY=http://127.0.0.1:7897 to send the upload through the proxy.

The token is read from, in order:
    $GITHUB_TOKEN
    %USERPROFILE%\\.config\\droidextend\\github.token
    %LOCALAPPDATA%\\DroidExtend\\github.token
It is never written to disk by this script, never put into .git/config, and
never committed: the push uses a one-shot URL and the remote stays clean.
"""
import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
HOST = os.path.join(ROOT, "host")
DIST = os.path.join(ROOT, "dist")
VERSION_PY = os.path.join(HOST, "version.py")
ISS = os.path.join(HERE, "installer", "DroidExtend.iss")
MANIFEST = os.path.join(ROOT, "android", "AndroidManifest.xml")

REPO = "Blank2007/DroidExtend"
API = "https://api.github.com/repos/" + REPO
UPLOADS = "https://uploads.github.com/repos/" + REPO
UA = "DroidExtend-release/1.0"

# 3.0.0-beta.3: the owner requires every beta release page to open with three
# identical warning lines.  Keep the exact text (including U+FE0F) in one place;
# release.py prepends it automatically so a forgotten line cannot slip through.
BETA_WARNING = "⚠️极度不建议更新该beta版"
BETA_WARNING_LINES = 3

GIT_CANDIDATES = [
    os.environ.get("GIT_EXE"),
    shutil.which("git"),
    r"C:\Program Files\Git\cmd\git.exe",
    r"C:\Program Files (x86)\Git\cmd\git.exe",
    os.path.join(os.environ.get("LOCALAPPDATA", ""), "Programs", "Git", "cmd", "git.exe"),
]

TOKEN_PATHS = [
    os.path.join(os.environ.get("USERPROFILE", ""), ".config", "droidextend", "github.token"),
    os.path.join(os.environ.get("LOCALAPPDATA", ""), "DroidExtend", "github.token"),
]


# 2.3.1: a release commit subject may contain characters outside the console
# codepage (the "✕" in 2.3.1's own subject killed the run right after the
# commit, because print() raised UnicodeEncodeError on the GBK stdout of a
# plain cmd.exe).  Reconfigure stdout once, up front, and printing can never be
# the thing that breaks a release.
try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
except Exception:
    pass


def say(msg):
    print(msg, flush=True)


def die(msg):
    say("ERROR: " + msg)
    sys.exit(1)


# --------------------------------------------------------------------------- io

def read_text(path):
    with open(path, "r", encoding="utf-8", errors="replace") as f:
        return f.read()


def write_text(path, text):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def find_git():
    for c in GIT_CANDIDATES:
        if c and os.path.isfile(c):
            return c
    die("找不到 git.exe —— 设一个 GIT_EXE 环境变量，或把 git 放进 PATH")


def read_token():
    tok = (os.environ.get("GITHUB_TOKEN") or "").strip()
    if tok:
        return tok, "$GITHUB_TOKEN"
    for p in TOKEN_PATHS:
        if p and os.path.isfile(p):
            tok = read_text(p).strip()
            if tok:
                return tok, p
    die("找不到 GitHub token。放到 %s，或设 GITHUB_TOKEN" % TOKEN_PATHS[0])


# ------------------------------------------------------------------- notes

def is_beta_release(version, prerelease=False):
    """True when the release page must carry the beta warning prefix."""
    return bool(prerelease) or "beta" in (version or "").lower()


def ensure_beta_warning(notes):
    """Return *notes* with exactly three warning lines at the very top."""
    text = (notes or "").replace("\r\n", "\n").replace("\r", "\n")
    lines = text.split("\n")
    while lines and (not lines[0].strip() or lines[0].strip() == BETA_WARNING):
        lines.pop(0)
    return "\n".join([BETA_WARNING] * BETA_WARNING_LINES + lines)


def normalize_release_notes(notes, version, prerelease=False):
    """Apply the beta warning prefix when needed; return (notes, prefixed)."""
    if not is_beta_release(version, prerelease):
        return notes or "", False
    return ensure_beta_warning(notes), True


def commit_subject_from_notes(notes, fallback="Release"):
    """First non-warning, non-empty line of the notes, without leading marks."""
    for line in (notes or "").splitlines():
        s = line.strip()
        if not s or s == BETA_WARNING:
            continue
        return s.lstrip("# ").strip()
    return fallback


# ----------------------------------------------------------------------- github

# urllib picks up the Windows *registry* proxy (a local Clash at 127.0.0.1:7897)
# even though HTTP_PROXY / HTTPS_PROXY are empty, and the registry proxy resets
# the 36 MB asset upload with "[Errno 10054] 远程主机强迫关闭了一个现有的连接".
# api.github.com and uploads.github.com both work fine direct, so say so here.
#
# 1.9.3: "fine direct" is not always true -- on a machine that can only reach
# GitHub through Clash, direct is dead (000) and everything has to go through
# the proxy.  Set DX_UPLOAD_PROXY=http://127.0.0.1:7897 for that case; unset it
# and the old direct behaviour comes back.
DIRECT = urllib.request.build_opener(urllib.request.ProxyHandler({}))
_UPSTREAM = os.environ.get("DX_UPLOAD_PROXY", "").strip()
if _UPSTREAM:
    DIRECT = urllib.request.build_opener(urllib.request.ProxyHandler(
        {"http": _UPSTREAM, "https": _UPSTREAM}))


def api(method, url, token, payload=None, timeout=120):
    data = None
    headers = {
        "Authorization": "token " + token,
        "User-Agent": UA,
        "Accept": "application/vnd.github+json",
    }
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with DIRECT.open(req, timeout=timeout) as r:
            body = r.read().decode("utf-8", "replace")
            return r.status, (json.loads(body) if body.strip() else {})
    except urllib.error.HTTPError as e:
        body = e.read().decode("utf-8", "replace")
        try:
            return e.code, json.loads(body)
        except ValueError:
            return e.code, {"message": body[:400]}
    except Exception as e:
        return 0, {"message": "%s: %s" % (type(e).__name__, e)}


def upload_asset(release_id, token, path, name=None):
    """Upload one file.  Direct connection on purpose - see the module docstring."""
    name = name or os.path.basename(path)
    size = os.path.getsize(path)
    url = "%s/releases/%d/assets?name=%s" % (UPLOADS, release_id, urllib.parse.quote(name))
    headers = {
        "Authorization": "token " + token,
        "User-Agent": UA,
        "Content-Type": "application/octet-stream",
        "Content-Length": str(size),
    }
    with open(path, "rb") as f:
        req = urllib.request.Request(url, data=f, headers=headers, method="POST")
        try:
            with DIRECT.open(req, timeout=1800) as r:
                return r.status, json.loads(r.read().decode("utf-8", "replace"))
        except urllib.error.HTTPError as e:
            body = e.read().decode("utf-8", "replace")
            return e.code, {"message": body[:400]}
        except Exception as e:
            return 0, {"message": "%s: %s" % (type(e).__name__, e)}


# -------------------------------------------------------------------------- git

class Git(object):
    def __init__(self, exe):
        self.exe = exe
        # Every token we have seen, so it can never reach a log or an error
        # message.  The one-shot push URL carries it in argv, and git echoes
        # argv back in its error output.
        self.secrets = []

    def watch(self, secret):
        if secret and secret not in self.secrets:
            self.secrets.append(secret)

    def redact(self, text):
        for s in self.secrets:
            text = text.replace(s, "***")
        return text

    def __call__(self, *args, **kw):
        check = kw.pop("check", True)
        cmd = [self.exe] + list(args)
        for a in args:
            if "@github.com" in a and "://" in a:
                self.watch(a.split("://", 1)[1].split("@", 1)[0].split(":", 1)[-1])
        p = subprocess.run(cmd, cwd=ROOT, capture_output=True)
        out = (p.stdout + p.stderr).decode("utf-8", "replace").strip()
        if check and p.returncode != 0:
            die("git %s 失败:\n%s" % (self.redact(" ".join(args)), self.redact(out)))
        return p.returncode, self.redact(out)


# ----------------------------------------------------------------------- version

def current_version():
    m = re.search(r'APP_VERSION\s*=\s*"([^"]+)"', read_text(VERSION_PY))
    return m.group(1) if m else None


def bump(ver, part):
    nums = [int(x) for x in re.findall(r"\d+", ver)[:3]]
    while len(nums) < 3:
        nums.append(0)
    idx = {"major": 0, "minor": 1, "patch": 2}[part]
    nums[idx] += 1
    for i in range(idx + 1, 3):
        nums[i] = 0
    return ".".join(str(n) for n in nums)


def set_version(ver):
    today = datetime.date.today().isoformat()
    t = read_text(VERSION_PY)
    t2 = re.sub(r'(APP_VERSION\s*=\s*")[^"]+(")', r"\g<1>%s\g<2>" % ver, t, count=1)
    t2 = re.sub(r'(APP_DATE\s*=\s*")[^"]+(")', r"\g<1>%s\g<2>" % today, t2, count=1)
    if t2 != t:
        write_text(VERSION_PY, t2)
        say("  host/version.py -> %s (%s)" % (ver, today))
    iss = read_text(ISS)
    iss2 = re.sub(r'(#define\s+AppVer\s+")[^"]+(")', r"\g<1>%s\g<2>" % ver, iss, count=1)
    if iss2 != iss:
        write_text(ISS, iss2)
        say("  tools/installer/DroidExtend.iss -> %s" % ver)
    # The APK carries its own version, and Android refuses an update whose
    # versionCode did not increase -- so bump it, but ONLY when the version is
    # actually moving.  Re-running the release on an already-bumped tree used to
    # inflate versionCode once per run, which left the repo out of step with the
    # APK that had already been built and uploaded.
    man = read_text(MANIFEST)
    m = re.search(r'android:versionCode="(\d+)"', man)
    old_name = re.search(r'android:versionName="([^"]+)"', man)
    if old_name and old_name.group(1) == ver:
        say("  android/AndroidManifest.xml 已是 %s，versionCode 不动" % ver)
        return
    code = (int(m.group(1)) + 1) if m else 1
    man2 = re.sub(r'(android:versionCode=")\d+(")', r"\g<1>%d\g<2>" % code, man, count=1)
    man2 = re.sub(r'(android:versionName=")[^"]+(")', r"\g<1>%s\g<2>" % ver, man2, count=1)
    if man2 != man:
        write_text(MANIFEST, man2)
        say("  android/AndroidManifest.xml -> versionCode %d / versionName %s" % (code, ver))


# ----------------------------------------------------------------------- builds

def build_apk():
    say("  building the APK ...")
    p = subprocess.run([sys.executable, os.path.join(ROOT, "android", "build.py")],
                       cwd=ROOT, capture_output=True)
    out = (p.stdout + p.stderr).decode("utf-8", "replace")
    if p.returncode != 0:
        say(out[-3000:])
        die("APK 构建失败")
    apk = os.path.join(DIST, "DroidExtend.apk")
    say("  -> %s (%d bytes)" % (apk, os.path.getsize(apk)))


def build_exe():
    say("  building DroidExtend.exe (PyInstaller) ...")
    pb = os.path.join(HERE, "pybuild")
    webui = os.path.join(HOST, "webui")
    cmd = [sys.executable, "-m", "PyInstaller", "--noconfirm", "--clean",
           "--onedir", "--windowed", "--name", "DroidExtend",
           # 1.6.9: the exe asks for administrator on every start.  Touch
           # injection is refused by Windows when a lower-integrity process
           # targets a higher-integrity window (UIPI), and enabling/disabling the
           # virtual display's device node needs admin anyway -- running elevated
           # turns both problems into zero prompts after the one at launch.
           "--uac-admin",
           "--icon", os.path.join(ROOT, "DroidExtend.ico"),
           "--paths", HOST,
           "--paths", webui,
           # 2.4.2: the interface is a WebView2 page now, so the page has to
           # travel with the exe, and pywebview ships .NET helpers of its own.
           "--add-data", os.path.join(webui, "web") + os.pathsep + "web",
           "--collect-all", "webview",
           "--hidden-import", "clr",
           "--distpath", os.path.join(pb, "out"),
           "--workpath", os.path.join(pb, "work"),
           "--specpath", pb,
           os.path.join(webui, "main.py")]
    p = subprocess.run(cmd, cwd=ROOT, capture_output=True)
    out = (p.stdout + p.stderr).decode("utf-8", "replace")
    if "Build complete!" not in out:
        say(out[-3000:])
        die("PyInstaller 构建失败")
    src = os.path.join(pb, "out", "DroidExtend")
    for item in os.listdir(src):
        s = os.path.join(src, item)
        d = os.path.join(ROOT, item)
        if os.path.isdir(s):
            if os.path.isdir(d):
                shutil.rmtree(d)
            shutil.copytree(s, d)
        else:
            shutil.copy2(s, d)
    say("  -> %s (%d bytes)" % (os.path.join(ROOT, "DroidExtend.exe"),
                                os.path.getsize(os.path.join(ROOT, "DroidExtend.exe"))))


def build_installer(ver):
    iscc = os.path.join(os.environ.get("LOCALAPPDATA", ""),
                        "Programs", "Inno Setup 6", "ISCC.exe")
    if not os.path.isfile(iscc):
        die("找不到 Inno Setup: %s" % iscc)
    say("  building the installer ...")
    p = subprocess.run([iscc, ISS], cwd=ROOT, capture_output=True)
    out = (p.stdout + p.stderr).decode("utf-8", "replace")
    exe = os.path.join(DIST, "DroidExtend-Setup-%s.exe" % ver)
    if p.returncode != 0 or not os.path.isfile(exe):
        say(out[-3000:])
        die("ISCC 构建失败")
    say("  -> %s (%d bytes)" % (exe, os.path.getsize(exe)))


# ------------------------------------------------------------------------- main

def main():
    ap = argparse.ArgumentParser(description="DroidExtend 打包 + 提交 + 推送 + 发版")
    ap.add_argument("version", nargs="?", help="目标版本号，例如 1.4.1")
    ap.add_argument("--bump", choices=["major", "minor", "patch"],
                    help="从当前版本号自增，而不是显式指定")
    ap.add_argument("--notes", help="release 说明的 markdown 文件")
    ap.add_argument("--message", help="提交标题（默认取 release 说明的第一行）")
    ap.add_argument("--build", action="store_true", help="先重建 APK / exe / 安装包")
    ap.add_argument("--prerelease", action="store_true",
                    help="标成预发布（beta 一类）：GitHub 的 latest 不会指向它，"
                         "程序里的「检查更新」也就不会催用户装")
    ap.add_argument("--dry-run", action="store_true", help="只打印将要做什么")
    ap.add_argument("--branch", help="要推送的分支（默认当前分支；预发布备份可推 rust-rewrite）")
    ap.add_argument("--asset", action="append", default=[], metavar="PATH",
                    help="额外随 release 上传的资产文件，可重复（例如验收报告、证据包）")
    args = ap.parse_args()

    cur = current_version()
    if not cur:
        die("读不出 host/version.py 里的 APP_VERSION")
    if args.bump:
        ver = bump(cur, args.bump)
    elif args.version:
        ver = args.version.lstrip("v")
    else:
        ver = cur
    tag = "v" + ver
    say("DroidExtend %s -> %s" % (cur, ver))

    token, token_src = read_token()
    say("token: %s (%d chars)" % (token_src, len(token)))
    git = Git(find_git())

    notes = read_text(args.notes) if args.notes else ""
    notes, beta_prefixed = normalize_release_notes(notes, ver, args.prerelease)
    if beta_prefixed:
        say("  beta warning: release body starts with %d x %s"
            % (BETA_WARNING_LINES, BETA_WARNING))
    extra_assets = [os.path.abspath(p) for p in args.asset]
    for f in extra_assets:
        if not os.path.isfile(f):
            die("缺少额外资产 %s" % f)

    if args.dry_run:
        say("\n[dry-run] 会写入版本号、提交、打 %s、推送分支 %s、建 release 并上传 %d 个产物"
            % (tag, args.branch or "<current>", 2 + len(extra_assets)))
        return 0

    # 1. version
    set_version(ver)

    # 2. builds
    exe = os.path.join(DIST, "DroidExtend-Setup-%s.exe" % ver)
    apk = os.path.join(DIST, "DroidExtend.apk")
    if args.build:
        say("building ...")
        build_apk()
        build_exe()
        build_installer(ver)
    for f in (exe, apk):
        if not os.path.isfile(f):
            die("缺少产物 %s —— 加 --build 让它现场构建" % f)
    assets = [exe, apk] + extra_assets
    seen_names = set()
    for f in assets:
        n = os.path.basename(f)
        if n in seen_names:
            die("资产文件名重复: %s" % n)
        seen_names.add(n)

    # 3. commit + tag
    git("add", "-A")
    _, status = git("status", "--porcelain")
    if status:
        subject = args.message or commit_subject_from_notes(notes, "Release " + ver)
        msg = subject if not notes else subject + "\n\n" + notes
        f = os.path.join(os.environ.get("TEMP", "."), "de_release_msg.txt")
        write_text(f, msg)
        git("commit", "-F", f)
        say("committed: %s" % subject)
    else:
        say("nothing to commit")
    code, _ = git("rev-parse", "-q", "--verify", "refs/tags/" + tag, check=False)
    if code == 0:
        say("tag %s already exists - reusing it" % tag)
    else:
        git("tag", "-a", tag, "-m", "DroidExtend " + ver)

    # 4. push commits (one-shot authenticated URL; the remote stays clean)
    auth = "https://%s:%s@github.com/%s.git" % (REPO.split("/")[0], token, REPO)
    _, cur_branch = git("rev-parse", "--abbrev-ref", "HEAD")
    branch = (args.branch or cur_branch).strip()
    if not branch or branch == "HEAD":
        die("当前是 detached HEAD，请用 --branch 指定要推送的分支")
    say("pushing %s ..." % branch)
    _, out = git("push", auth, branch)
    say("  " + (out.splitlines()[-1] if out else "ok"))

    # The tag goes through the API rather than `git push <tag>`: pushing a brand
    # new tag object hangs forever here (the smart-HTTP advertisement comes back
    # fine, then git never sends the pack -- reproducible with a 60 s timeout,
    # while `git push main` in the same run succeeds).  The API does not.
    head = git("rev-parse", "HEAD")[1].strip()
    st, _ = api("GET", API + "/git/ref/tags/" + urllib.parse.quote(tag), token)
    if st == 200:
        say("remote tag %s already exists - leaving it alone" % tag)
    else:
        st, tobj = api("POST", API + "/git/tags", token, {
            "tag": tag, "message": "DroidExtend " + ver,
            "object": head, "type": "commit"})
        if st not in (200, 201):
            die("创建 tag 对象失败 (%s): %s" % (st, tobj))
        st, robj = api("POST", API + "/git/refs", token, {
            "ref": "refs/tags/" + tag, "sha": tobj["sha"]})
        if st not in (200, 201):
            die("创建 tag ref 失败 (%s): %s" % (st, robj))
        say("tag %s -> %s (api)" % (tag, head[:7]))

    # 5. release (create, or patch the body of an existing one)
    body = notes.rstrip()
    hashes = []
    for f in assets:
        n = os.path.basename(f)
        hashes.append("| `%s` | %d bytes | `%s` |" % (n, os.path.getsize(f), sha256(f)))
    body += ("\n\n### 校验\n\n| 文件 | 大小 | SHA256 |\n|---|---|---|\n"
             + "\n".join(hashes) + "\n")

    st, rel = api("GET", API + "/releases/tags/" + tag, token)
    if st == 200:
        say("release %s already exists - updating its notes" % tag)
        st, rel = api("PATCH", API + "/releases/%d" % rel["id"], token,
                      {"body": body, "name": "DroidExtend " + ver,
                       "prerelease": bool(args.prerelease)})
        if st != 200:
            die("更新 release 失败: %s" % rel)
    else:
        st, rel = api("POST", API + "/releases", token, {
            "tag_name": tag,
            "target_commitish": head,
            "name": "DroidExtend " + ver,
            "body": body,
            "draft": False,
            "prerelease": bool(args.prerelease),
        })
        if st not in (200, 201):
            die("创建 release 失败: %s" % rel)
        say("release created: %s" % rel["html_url"])

    # 6. upload
    have = {a["name"] for a in rel.get("assets", [])}
    for f in assets:
        n = os.path.basename(f)
        if n in have:
            say("  %s already uploaded - skipping" % n)
            continue
        say("  uploading %s (%d bytes) ..." % (n, os.path.getsize(f)))
        st, r = upload_asset(rel["id"], token, f, name=n)
        if st not in (200, 201):
            die("上传 %s 失败 (%s): %s" % (n, st, r))
        say("    -> %s" % r.get("browser_download_url", "?"))

    say("\ndone: %s" % rel.get("html_url", tag))
    return 0


if __name__ == "__main__":
    sys.exit(main())
