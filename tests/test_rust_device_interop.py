"""Stage 2 device-management interop tests (Rust dx-app vs legacy Python oracle).

Run with::

    python -B -m unittest tests.test_rust_device_interop -v

The tests execute a *copy* of the built dx-app binary from a temporary
directory with an isolated environment (DROIDEXTEND_HOME, USERPROFILE, HOME,
LOCALAPPDATA, TEMP, TMP) and talk to a compiled fake adb (same C# fixture as
the Rust stage2_contract tests: rust/dx-device/tests/fixtures/fake_adb.cs).

Oracle comparisons import the legacy host modules (host/apkver.py, host/adb.py,
host/i18n.py) directly and monkeypatch ``Adb.run`` so no real adb or phone is
touched.  host/session.py cannot be imported here (it pulls in the GUI stack),
so its probe/find wording is reconstructed from host/session.py:789-829 with
the legacy i18n table.

Binary lookup: DX_APP_EXE, then DX_APP_BIN, then
rust/target/{release,debug}/dx-app.exe.  Without a binary the module skips.
"""
import atexit
import io
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_HOST = os.path.join(_ROOT, "host")
if _HOST not in sys.path:
    sys.path.insert(0, _HOST)

import adb as host_adb  # noqa: E402
import apkver as host_apkver  # noqa: E402
import i18n as host_i18n  # noqa: E402

DEFAULT_PACKAGE = "com.droidextend"
DEFAULT_COMPONENT = "com.droidextend/.MainActivity"
FAKE_ADB_SOURCE = os.path.join(_ROOT, "rust", "dx-device", "tests", "fixtures", "fake_adb.cs")
DIST_APKS = [
    os.path.join(_ROOT, "dist", "DroidExtend.apk"),
    os.path.join(_ROOT, "dist", "DroidExtend-unsigned.apk"),
]
CSC_CANDIDATES = [
    r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe",
    r"C:\Windows\Microsoft.NET\Framework\v4.0.30319\csc.exe",
]


def _find_dx_app():
    candidates = []
    for name in ("DX_APP_EXE", "DX_APP_BIN"):
        value = os.environ.get(name)
        if value:
            candidates.append(value)
    candidates.extend([
        os.path.join(_ROOT, "rust", "target", "release", "dx-app.exe"),
        os.path.join(_ROOT, "rust", "target", "debug", "dx-app.exe"),
    ])
    for candidate in candidates:
        if candidate and os.path.isfile(candidate):
            return os.path.abspath(candidate)
    return None


DX_APP = _find_dx_app()
SKIP_REASON = "dx-app binary not found; build the rust workspace or set DX_APP_EXE"
_FAKE_EXE = None


def _fake_adb_template():
    global _FAKE_EXE
    if _FAKE_EXE is not None:
        return _FAKE_EXE
    csc = next((path for path in CSC_CANDIDATES if os.path.isfile(path)), None)
    if csc is None or not os.path.isfile(FAKE_ADB_SOURCE):
        return None
    temp_dir = tempfile.mkdtemp(prefix="dx-stage2-fake-adb-")
    atexit.register(shutil.rmtree, temp_dir, True)
    exe = os.path.join(temp_dir, "fake-adb.exe")
    proc = subprocess.run(
        [csc, "/nologo", "/out:" + exe, FAKE_ADB_SOURCE],
        cwd=temp_dir, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120,
    )
    if proc.returncode != 0 or not os.path.isfile(exe):
        return None
    _FAKE_EXE = exe
    return _FAKE_EXE


def oracle_devices(run_result):
    adb = host_adb.Adb(exe="adb")
    adb.run = lambda *args, **kwargs: run_result
    return adb.devices()


def oracle_devices_fields(row):
    return {k: v for k, v in row.items() if k not in ("serial", "state", "raw", "label")}


def oracle_installed_version(run_result, package=DEFAULT_PACKAGE):
    adb = host_adb.Adb(exe="adb")
    adb.run = lambda *args, **kwargs: run_result
    return adb.installed_version("SER123", package)


def oracle_decision(apk_present, local, installed, reinstall):
    if not apk_present:
        return "no_apk_file"
    if installed is None:
        return "install_missing"
    if reinstall:
        return "reinstall"
    code, _name = local
    had, _had_name = installed
    if not code or not had:
        return "unknown_version"
    if code <= had:
        return "up_to_date"
    return "older_on_phone"


def oracle_probe_message(rows, lang):
    """Legacy Session.probe_device wording (host/session.py:789-816)."""
    host_i18n.set_lang(lang)
    ready = [r for r in rows if r["state"] == "device"]
    if ready:
        return ready[0]
    if not rows:
        return host_i18n.t(
            "数据线上没有设备（也可能 USB 调试没打开）",
            "there is no device on the cable (or USB debugging is off)",
        )
    if any(r["state"] == "unauthorized" for r in rows):
        return host_i18n.t(
            "手机还没授权这台电脑，在手机上点「允许」",
            "the phone has not authorised this PC yet -- tap Allow on the phone",
        )
    states = ", ".join("%s=%s" % (r["serial"], r["state"]) for r in rows)
    return host_i18n.t("设备状态不对：%s", "the device is in the wrong state: %s") % states


def oracle_find_message(rows, lang):
    host_i18n.set_lang(lang)
    states = ", ".join("%s=%s" % (r["serial"], r["state"]) for r in rows) or "无"
    return host_i18n.t(
        "没有可用的安卓设备（adb devices: %s）",
        "No usable Android device (adb devices: %s)",
    ) % states


def build_axml_document(attrs, utf8=True, tag="manifest"):
    """Build a minimal binary AndroidManifest.xml for the oracle vectors."""
    strings = [tag]
    for attr in attrs:
        for value in (attr["name"], attr.get("raw"), attr.get("data")):
            if value is not None and not isinstance(value, int) and value not in strings:
                strings.append(value)
    offsets = []
    blob = bytearray()
    for text in strings:
        offsets.append(len(blob))
        if utf8:
            encoded = text if isinstance(text, bytes) else text.encode("utf-8")
            char_len = len(encoded) if isinstance(text, bytes) else len(text)
            for length in (char_len, len(encoded)):
                if length > 0x7F:
                    blob.append(0x80 | ((length >> 8) & 0x7F))
                    blob.append(length & 0xFF)
                else:
                    blob.append(length)
            blob.extend(encoded)
            blob.append(0)
        else:
            encoded = text.encode("utf-16-le")
            units = len(encoded) // 2
            if units > 0x7FFF:
                blob.extend(struct.pack("<HH", 0x8000 | ((units >> 16) & 0x7FFF), units & 0xFFFF))
            else:
                blob.extend(struct.pack("<H", units))
            blob.extend(encoded)
            blob.extend(b"\x00\x00")
    while len(blob) % 4 != 0:
        blob.append(0)
    pool_header_size = 28
    strings_start = pool_header_size + 4 * len(strings)
    pool_size = strings_start + len(blob)
    pool = bytearray()
    pool.extend(struct.pack(
        "<HHIIIIII", 0x0001, pool_header_size, pool_size, len(strings), 0,
        0x00000100 if utf8 else 0, strings_start, 0,
    ))
    for offset in offsets:
        pool.extend(struct.pack("<I", offset))
    pool.extend(blob)
    def idx(value):
        if value is None:
            return 0xFFFFFFFF
        if isinstance(value, int):
            return value
        return strings.index(value)
    records = bytearray()
    for attr in attrs:
        raw = attr.get("raw")
        if isinstance(raw, int):
            raw_value = raw
        elif isinstance(raw, (str, bytes)):
            raw_value = strings.index(raw)
        else:
            raw_value = -1
        data = attr.get("data")
        records.extend(struct.pack(
            "<IIiHBBI",
            0xFFFFFFFF,
            strings.index(attr["name"]),
            raw_value,
            8,
            0,
            attr["dtype"],
            idx(data),
        ))
    attr_count = len(attrs)
    chunk_size = 36 + 20 * attr_count
    element = bytearray()
    element.extend(struct.pack(
        "<HHIIIII", 0x0102, 16, chunk_size, 0, 0xFFFFFFFF, 0xFFFFFFFF, strings.index(tag),
    ))
    element.extend(struct.pack("<HHHHHH", 20, 20, attr_count, 0, 0, 0))
    element.extend(records)
    total = 8 + len(pool) + len(element)
    out = bytearray()
    out.extend(struct.pack("<HHI", 0x0003, 8, total))
    out.extend(pool)
    out.extend(element)
    return bytes(out)


def make_zip(entries):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, data in entries:
            archive.writestr(name, data)
    return buf.getvalue()


def make_apk(manifest_bytes, name="AndroidManifest.xml", compression=zipfile.ZIP_DEFLATED):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", compression) as archive:
        archive.writestr(name, manifest_bytes)
    return buf.getvalue()


def isolated_env(tmp, temp_dir):
    env = dict(os.environ)
    env["DROIDEXTEND_HOME"] = os.path.join(tmp, "home")
    env["USERPROFILE"] = os.path.join(tmp, "profile")
    env["HOME"] = os.path.join(tmp, "profile")
    env["LOCALAPPDATA"] = os.path.join(tmp, "localappdata")
    env["TEMP"] = temp_dir
    env["TMP"] = temp_dir
    return env


class CliResult:
    def __init__(self, code, stdout, stderr):
        self.code = code
        self.stdout = stdout
        self.stderr = stderr


def adb_reply(lines, code=0, err=None):
    body = ["#OUT"] + list(lines)
    for line in err or []:
        body.append("#ERR " + line)
    body.append("#CODE %d" % code)
    return body


class _InteropCase(unittest.TestCase):
    def setUp(self):
        super().setUp()
        if DX_APP is None:
            self.skipTest(SKIP_REASON)
        self.tmp = tempfile.mkdtemp(prefix="dx-stage2-interop-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.home = os.path.join(self.tmp, "home")
        self.profile = os.path.join(self.tmp, "profile")
        self.localappdata = os.path.join(self.tmp, "localappdata")
        self.temp = os.path.join(self.tmp, "temp")
        self.root = os.path.join(self.tmp, "root")
        self.work = os.path.join(self.tmp, "work")
        for path in (self.home, self.profile, self.localappdata, self.temp, self.root, self.work):
            os.makedirs(path, exist_ok=True)
        template = _fake_adb_template()
        self.fake_available = template is not None
        self.fake_dir = os.path.join(self.tmp, "fake")
        os.makedirs(self.fake_dir)
        if template is not None:
            self.fake_adb = os.path.join(self.fake_dir, "fake-adb.exe")
            shutil.copy2(template, self.fake_adb)
        else:
            self.fake_adb = None
        bin_dir = os.path.join(self.tmp, "bin")
        os.makedirs(bin_dir)
        self.exe = os.path.join(bin_dir, "dx-app.exe")
        shutil.copy2(DX_APP, self.exe)
        self.env = isolated_env(self.tmp, self.temp)

    def require_fake_adb(self):
        if not self.fake_available:
            self.skipTest("csc.exe or fake_adb.cs not available")

    def run_device(self, *args, timeout=120):
        proc = subprocess.run(
            [self.exe, "device", *args], cwd=self.work, env=self.env,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout,
        )
        return CliResult(
            proc.returncode,
            proc.stdout.decode("utf-8", "replace"),
            proc.stderr.decode("utf-8", "replace"),
        )

    def parse_json(self, res):
        self.assertTrue(res.stdout.strip() != "", "empty stdout; rc=%s stderr=%s" % (res.code, res.stderr))
        try:
            obj = json.loads(res.stdout)
        except ValueError as exc:
            self.fail("stdout is not JSON (%s): %r" % (exc, res.stdout[:400]))
        self.assertIsInstance(obj, dict)
        return obj

    def device_json(self, *args, timeout=120):
        res = self.run_device(*(args + ("--json",)), timeout=timeout)
        return res, self.parse_json(res)

    def write_rules(self, rules):
        lines = []
        for pattern, body in rules:
            lines.append("#MATCH " + pattern)
            lines.extend(body)
        path = os.path.join(self.fake_dir, "fake-adb.rules")
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write("\n".join(lines))
        calls = os.path.join(self.fake_dir, "fake-adb.calls")
        if os.path.exists(calls):
            os.remove(calls)

    def calls(self):
        path = os.path.join(self.fake_dir, "fake-adb.calls")
        if not os.path.isfile(path):
            return []
        with open(path, "r", encoding="utf-8") as fh:
            return [line for line in fh.read().splitlines() if line]

    def make_local_apk(self, rel_path, code=50, name="5.0"):
        attrs = [
            {"name": "versionCode", "raw": None, "dtype": 0x10, "data": code},
            {"name": "versionName", "raw": name, "dtype": 0x03, "data": name},
        ]
        data = make_apk(build_axml_document(attrs))
        full = os.path.join(self.work, rel_path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "wb") as fh:
            fh.write(data)
        return full

    def assert_no_side_effects(self):
        self.assertEqual(os.listdir(self.home), [])
        other_local = [n for n in os.listdir(self.localappdata) if n != "Microsoft"]
        self.assertEqual(other_local, [])
        extra = [name for name in os.listdir(self.profile) if name != "AppData"]
        self.assertEqual(extra, [])



def old_devices_rows(lines):
    text = "".join(line + "\r\n" for line in lines)
    return oracle_devices((0, text)), text


class ApkVersionOracleTests(_InteropCase):
    def _check_apk(self, apk_path, label):
        res, obj = self.device_json("apk-version", "--apk", apk_path)
        old_code, old_name = host_apkver.read_apk_version(apk_path)
        known = old_code is not None or old_name is not None
        self.assertEqual(obj.get("version_code"), old_code, "%s: version_code" % label)
        self.assertEqual(obj.get("version_name"), old_name, "%s: version_name" % label)
        self.assertEqual(obj.get("ok"), known, "%s: ok" % label)
        self.assertEqual(res.code, 0 if known else 1, "%s: exit code" % label)
        human = self.run_device("apk-version", "--apk", apk_path)
        if known:
            self.assertEqual(obj.get("error"), None, label)
            self.assertEqual(human.code, 0, label)
            code_text = "?" if old_code is None else str(old_code)
            name_text = "?" if old_name is None else old_name
            self.assertEqual(
                human.stdout.strip(),
                "%s: %s (versionCode %s)" % (apk_path, name_text, code_text),
                "%s: human" % label,
            )
            self.assertEqual(human.stderr, "", label)
        else:
            self.assertEqual(obj.get("error"), "unknown APK version", label)
            self.assertEqual(human.code, 1, label)
            self.assertEqual(human.stdout.strip(), "unknown: %s" % apk_path, label)
            self.assertEqual(human.stderr.strip(), "unknown APK version", label)

    def _write_apk(self, name, manifest_bytes):
        path = os.path.join(self.work, name)
        with open(path, "wb") as fh:
            fh.write(make_apk(manifest_bytes))
        return path

    def test_bundled_apks_match_apkver_oracle(self):
        for path in DIST_APKS:
            self.assertTrue(os.path.isfile(path), "missing bundled APK %s" % path)
            self._check_apk(path, os.path.basename(path))
        self.assertEqual(host_apkver.read_apk_version(DIST_APKS[0]), (75, "3.0.0-beta.10"))
        self.assertEqual(host_apkver.read_apk_version(DIST_APKS[1]), (9, "1.5.1"))

    def test_axml_vectors_match_apkver_oracle(self):
        cases = [
            ("dec_str", [
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 67},
                {"name": "versionName", "raw": "3.0.0-beta.2", "dtype": 0x03, "data": "3.0.0-beta.2"},
            ]),
            ("hex_code", [
                {"name": "versionCode", "raw": None, "dtype": 0x11, "data": 42},
                {"name": "versionName", "raw": None, "dtype": 0x03, "data": "2.0"},
            ]),
            ("wrong_code_dtype", [
                {"name": "versionCode", "raw": None, "dtype": 0x03, "data": 7},
                {"name": "versionName", "raw": "1.0", "dtype": 0x03, "data": "1.0"},
            ]),
            ("dup_code_dec_then_dec", [
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 5},
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 7},
                {"name": "versionName", "raw": "1", "dtype": 0x03, "data": "1"},
            ]),
            ("dup_code_bad_then_dec", [
                {"name": "versionCode", "raw": None, "dtype": 0x03, "data": 1},
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 9},
            ]),
            ("dup_code_dec_then_bad", [
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 9},
                {"name": "versionCode", "raw": None, "dtype": 0x03, "data": 1},
            ]),
            ("name_raw_over_data", [
                {"name": "versionName", "raw": "1.1", "dtype": 0x03, "data": "2.2"},
            ]),
            ("name_typed_string_only", [
                {"name": "versionName", "raw": None, "dtype": 0x03, "data": "3.3"},
            ]),
            ("name_wrong_dtype_ignored", [
                {"name": "versionName", "raw": None, "dtype": 0x10, "data": 3},
            ]),
            ("name_first_good_second_wrong_dtype", [
                {"name": "versionName", "raw": "A", "dtype": 0x03, "data": "A"},
                {"name": "versionName", "raw": None, "dtype": 0x10, "data": 1},
            ]),
            ("name_first_wrong_dtype_second_good", [
                {"name": "versionName", "raw": None, "dtype": 0x10, "data": 1},
                {"name": "versionName", "raw": "B", "dtype": 0x03, "data": "B"},
            ]),
            ("name_raw_out_of_range", [
                {"name": "versionName", "raw": 999, "dtype": 0x03, "data": "4.4"},
            ]),
            ("name_data_out_of_range", [
                {"name": "versionName", "raw": None, "dtype": 0x03, "data": 999},
            ]),
            ("unknown_attrs_and_order", [
                {"name": "versionName", "raw": "5.5", "dtype": 0x03, "data": "5.5"},
                {"name": "label", "raw": "Hi", "dtype": 0x03, "data": "Hi"},
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 55},
            ]),
            ("empty_name", [
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 50},
                {"name": "versionName", "raw": "", "dtype": 0x03, "data": ""},
            ]),
            ("unicode_name", [
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 8},
                {"name": "versionName", "raw": "测试版-\u03b2", "dtype": 0x03, "data": "测试版-\u03b2"},
            ]),
            ("emoji_name", [
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 9},
                {"name": "versionName", "raw": "v1-\U0001F600", "dtype": 0x03, "data": "v1-\U0001F600"},
            ]),
            ("long_name", [
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 10},
                {"name": "versionName", "raw": "x" * 200, "dtype": 0x03, "data": "x" * 200},
            ]),
            ("bad_utf8_name", [
                {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 11},
                {"name": "versionName", "raw": b"bad\xff", "dtype": 0x03, "data": b"bad\xff"},
            ]),
            ("no_attrs", []),
        ]
        for index, (label, attrs) in enumerate(cases):
            has_bytes = any(isinstance(a.get("raw"), bytes) or isinstance(a.get("data"), bytes) for a in attrs)
            for utf8 in ((True,) if has_bytes else (True, False)):
                manifest = build_axml_document(attrs, utf8=utf8)
                path = self._write_apk("vec-%02d-%s.apk" % (index, "u8" if utf8 else "u16"), manifest)
                self._check_apk(path, "%s/%s" % (label, "u8" if utf8 else "u16"))
        wrong_tag = self._write_apk("vec-wrongtag.apk", build_axml_document(
            [{"name": "versionCode", "raw": None, "dtype": 0x10, "data": 5}], tag="application"))
        self._check_apk(wrong_tag, "tag!=manifest")
        self.assertEqual(host_apkver.read_apk_version(wrong_tag), (None, None))

    def test_corrupt_archives_match_apkver_oracle(self):
        valid = build_axml_document([
            {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 67},
            {"name": "versionName", "raw": "3.0.0", "dtype": 0x03, "data": "3.0.0"},
        ])
        truncations = []
        for cut in (0, 1, 7, 8, 12, 20, 40, len(valid) // 2, len(valid) - 1):
            truncations.append(("trunc-%d" % cut, valid[:cut]))
        cases = [("junk", b"not a zip at all"), ("empty", b"")]
        for name, data in truncations:
            cases.append((name, make_apk(data)))
        cases.append(("no_manifest", make_apk(b"x", name="other.xml")))
        for name, data in cases:
            path = os.path.join(self.work, "corrupt-%s.apk" % name)
            with open(path, "wb") as fh:
                fh.write(data)
            self.assertEqual(host_apkver.read_apk_version(path), (None, None), name)
            self._check_apk(path, name)
        stored = os.path.join(self.work, "stored.apk")
        with open(stored, "wb") as fh:
            fh.write(make_apk(valid, compression=zipfile.ZIP_STORED))
        self.assertEqual(host_apkver.read_apk_version(stored), (67, "3.0.0"))
        self._check_apk(stored, "stored")

    def test_oversized_manifest_designed_divergence(self):
        valid = build_axml_document([
            {"name": "versionCode", "raw": None, "dtype": 0x10, "data": 67},
            {"name": "versionName", "raw": "3.0.0", "dtype": 0x03, "data": "3.0.0"},
        ])
        padded = valid + b"\x00" * (9 * 1024 * 1024)
        path = os.path.join(self.work, "oversized.apk")
        with open(path, "wb") as fh:
            fh.write(make_apk(padded))
        self.assertEqual(host_apkver.read_apk_version(path), (67, "3.0.0"))
        res, obj = self.device_json("apk-version", "--apk", path)
        self.assertEqual(res.code, 1)
        self.assertIs(obj.get("ok"), False)
        self.assertEqual(obj.get("error"), "unknown APK version")
        self.assertEqual(obj.get("version_code"), None)
        self.assertEqual(obj.get("version_name"), None)
        human = self.run_device("apk-version", "--apk", path)
        self.assertEqual(human.stdout.strip(), "unknown: %s" % path)
        self.assertEqual(human.stderr.strip(), "unknown APK version")


class DevicesOracleTests(_InteropCase):
    def setUp(self):
        super().setUp()
        self.require_fake_adb()

    def _devices(self, lines, code=0, lang=None, extra=()):
        self.write_rules([("devices -l", adb_reply(lines, code=code))])
        args = ["devices", "--adb", self.fake_adb] + list(extra)
        if lang:
            args += ["--lang", lang]
        res, obj = self.device_json(*args)
        return res, obj

    def _assert_parity(self, lines, label):
        old_rows, text = old_devices_rows(lines)
        res, obj = self._devices(lines)
        self.assertEqual(res.code, 0, "%s: rc stderr=%r" % (label, res.stderr))
        self.assertIs(obj["ok"], True, label)
        self.assertEqual(obj["raw"], text, "%s: raw" % label)
        self.assertEqual(len(obj["devices"]), len(old_rows), "%s: row count" % label)
        for index, (got, old) in enumerate(zip(obj["devices"], old_rows)):
            self.assertEqual(got["serial"], old["serial"], "%s[%d]: serial" % (label, index))
            self.assertEqual(got["state"], old["state"], "%s[%d]: state" % (label, index))
            self.assertEqual(got["raw"], old["raw"], "%s[%d]: row raw" % (label, index))
            self.assertEqual(got["fields"], oracle_devices_fields(old), "%s[%d]: fields" % (label, index))
            self.assertEqual(got["label"], old["label"], "%s[%d]: label" % (label, index))

    def test_parity_cases_match_legacy_parser(self):
        header = "List of devices attached"
        cases = [
            ("standard", [header, "SER123\tdevice model:Pixel_7 product:foo transport_id:1"]),
            ("two_ready", [header, "SER1\tdevice model:A", "SER2\tdevice model:B"]),
            ("no_fields", [header, "SER1\tdevice"]),
            ("unknown_state", [header, "SER1\tweird model:X"]),
            ("colonless_tokens", [header, "SER1 device model:phone no-colon foo:bar:baz"]),
            ("duplicate_fields", [header, "SER1 device model:A model:B"]),
            ("banner_after_header", [header, "* daemon started successfully", "SER1 device"]),
            ("empty_lines", [header, "", "SER1 device", ""]),
            ("single_token_skipped", [header, "lonely", "SER1 device"]),
            ("states", [header, "A\toffline", "B\tunauthorized", "C\trecovery", "D\tfastboot"]),
            ("module_serial", [header, "192.168.1.5:5555\tdevice model:Phone"]),
        ]
        for label, lines in cases:
            self._assert_parity(lines, label)
        res, obj = self._devices([header, "SER123\tdevice model:Pixel_7 product:foo"])
        self.assertEqual(obj["devices"][0]["label"], "Pixel_7  [device]  SER123")
        self.assertEqual(obj["devices"][0]["fields"], {"model": "Pixel_7", "product": "foo"})
        human = self.run_device("devices", "--adb", self.fake_adb)
        self.assertEqual(human.stdout.splitlines()[0], "Pixel_7  [device]  SER123")
        self.assertIn("List of devices attached", human.stdout)

    def test_designed_divergences_from_legacy_parser(self):
        header = "List of devices attached"
        lines = [header, "  SER1\tdevice model:A  "]
        old_rows, _text = old_devices_rows(lines)
        _res, obj = self._devices(lines)
        self.assertEqual(obj["devices"][0]["raw"], "  SER1\tdevice model:A  ")
        self.assertEqual(old_rows[0]["raw"], "SER1\tdevice model:A")
        self.assertEqual(obj["devices"][0]["fields"], {"model": "A"})
        lines2 = [header, "SER1\tdevice model:"]
        _old2, _ = old_devices_rows(lines2)
        _res, obj2 = self._devices(lines2)
        self.assertEqual(obj2["devices"][0]["fields"], {"model": ""})
        self.assertEqual(obj2["devices"][0]["label"], "SER1  [device]  SER1")
        lines3 = ["* daemon not running; starting now at tcp:5037", "* daemon started successfully",
                  header, "SER1\tdevice model:A"]
        old_rows3, _ = old_devices_rows(lines3)
        self.assertNotEqual(len(old_rows3), 1)
        _res, obj3 = self._devices(lines3)
        self.assertEqual(len(obj3["devices"]), 1)
        self.assertEqual(obj3["devices"][0]["serial"], "SER1")
        lines4 = ["adb server version (41) doesn't match this client (39); killing...", header,
                  "adb: device offline", "SER1\tdevice"]
        old_rows4, _ = old_devices_rows(lines4)
        self.assertGreater(len(old_rows4), 1)
        _res, obj4 = self._devices(lines4)
        self.assertEqual([d["serial"] for d in obj4["devices"]], ["SER1"])

    def test_nonzero_exit_is_error(self):
        res, obj = self._devices(["error: device offline"], code=1)
        self.assertEqual(res.code, 1)
        self.assertIs(obj["ok"], False)
        self.assertIn("error: device offline", obj["error"])
        self.assertIn("adb 没有应答：", obj["user_message"])
        self.assertIn("error: device offline", res.stderr)
        res_en, obj_en = self.device_json("devices", "--adb", self.fake_adb, "--lang", "en")
        self.assertIn("adb did not answer: ", obj_en["user_message"])


class ApkPlanOracleTests(_InteropCase):
    DEVICES = ["List of devices attached", "SER123\tdevice model:Pixel_7"]

    def setUp(self):
        super().setUp()
        self.require_fake_adb()

    def _plan(self, dumpsys_lines, packages=True, dumpsys_code=0, pm_code=0, lang=None):
        apk = self.make_local_apk("app.apk", code=50, name="5.0")
        pm = ["package:/data/app/com.droidextend/base.apk"] if packages else [""]
        rules = [
            ("devices -l", adb_reply(self.DEVICES)),
            ("-s SER123 shell pm path com.droidextend", adb_reply(pm, code=pm_code)),
            ("-s SER123 shell dumpsys package com.droidextend", adb_reply(dumpsys_lines, code=dumpsys_code)),
        ]
        self.write_rules(rules)
        args = ["apk-plan", "--adb", self.fake_adb, "--apk", "app.apk"]
        if lang:
            args += ["--lang", lang]
        res, obj = self.device_json(*args)
        return res, obj, apk

    def _assert_plan_parity(self, label, dumpsys_lines, dumpsys_code=0):
        res, obj, _apk = self._plan(dumpsys_lines, dumpsys_code=dumpsys_code)
        self.assertEqual(res.code, 0, "%s stderr=%r" % (label, res.stderr))
        old_code, old_name = oracle_installed_version(
            (dumpsys_code, "\n".join(dumpsys_lines) + "\n"))
        old_kind = oracle_decision(True, (50, "5.0"), (old_code, old_name), False)
        self.assertEqual(obj["decision"]["kind"], old_kind, "%s: kind" % label)
        self.assertEqual(obj["installed"], {"code": old_code, "name": old_name}, "%s: installed" % label)
        self.assertEqual(obj["local"], {"code": 50, "name": "5.0"}, label)
        expected_suggestion = {
            "up_to_date": None,
            "older_on_phone": None,
            "unknown_version": None,
        }[old_kind]
        if old_kind == "up_to_date":
            self.assertEqual(
                obj["suggestion"],
                "APK 已是最新（手机 %s / versionCode %d，这里 %s）"
                % (old_name or "?", old_code, "5.0"),
                label)
        elif old_kind == "older_on_phone":
            self.assertEqual(
                obj["suggestion"],
                "手机上的 App 是旧的：手机 %s（versionCode %d），这里是 %s（%d）"
                % (old_name or "?", old_code, "5.0", 50),
                label)
        else:
            self.assertEqual(
                obj["suggestion"],
                "APK 已安装：跳过安装（查不到手机上的版本号，勾“每次重新安装 APK”可强制重装）",
                label)
        self.assertEqual(
            obj["decision"]["kind"],
            "unknown_version" if old_kind == "unknown_version" else old_kind)
        return obj

    def test_dumpsys_cases_match_legacy(self):
        cases = [
            ("newer_phone", ["Packages:", "  Package [com.droidextend] (abc):",
                             "    versionCode=67 minSdk=24", "    versionName=3.0.0-beta.2"], 0),
            ("older_phone", ["    versionCode=40", "    versionName=4.0"], 0),
            ("equal", ["    versionCode=50", "    versionName=5.0"], 0),
            ("zero_code", ["    versionCode=0", "    versionName=0.0"], 0),
            ("only_name", ["    versionName=5.0"], 0),
            ("only_code_older", ["    versionCode=40"], 0),
            ("only_code_newer", ["    versionCode=60"], 0),
            ("name_with_space", ["    versionCode=40 versionName= 5.0"], 0),
            ("first_code_wins", ["versionCode=10 versionCode=40", "versionName=1.0"], 0),
            ("bad_then_good_code", ["versionCode=abc versionName=4.0 versionCode=40"], 0),
            ("space_after_marker", ["versionCode= 5 versionCode=40 versionName=4.0"], 0),
            ("digit_prefix", ["versionCode=40x versionName=4.0"], 0),
            ("max_u32", ["versionCode=4294967295 versionName=99.0"], 0),
            ("rc_nonzero", ["versionCode=40 versionName=4.0"], 1),
            ("empty_output", [], 0),
        ]
        for label, lines, code in cases:
            self._assert_plan_parity(label, lines, dumpsys_code=code)

    def test_designed_u32_overflow_divergence(self):
        old_code, _ = oracle_installed_version((0, "versionCode=4294967296 versionName=4.0\n"))
        self.assertEqual(old_code, 4294967296)
        res, obj, _apk = self._plan(["versionCode=4294967296 versionName=4.0"])
        self.assertEqual(res.code, 0)
        self.assertEqual(obj["installed"], {"code": None, "name": "4.0"})
        self.assertEqual(obj["decision"]["kind"], "unknown_version")

    def test_not_installed_and_missing_apk(self):
        _res, obj, _apk = self._plan(["versionCode=40"], packages=False)
        self.assertEqual(obj["installed"], None)
        self.assertEqual(obj["decision"]["kind"], "install_missing")
        self.assertEqual(obj["decision"]["version_label"], "5.0")
        self.assertEqual(obj["suggestion"], "手机上没有 App，需要安装 5.0")
        _res, obj, _apk = self._plan(["versionCode=40"], packages=False, pm_code=1)
        self.assertEqual(obj["installed"], None)
        self.assertEqual(obj["decision"]["kind"], "install_missing")
        _res, obj, _apk = self._plan(["versionCode=40"], packages=True, pm_code=1)
        self.assertEqual(obj["installed"], {"code": 40, "name": None})
        self.assertEqual(obj["decision"]["kind"], "older_on_phone")
        self.write_rules([("devices -l", adb_reply(self.DEVICES))])
        res, obj = self.device_json("apk-plan", "--adb", self.fake_adb, "--apk", "nope.apk")
        self.assertEqual(res.code, 0)
        self.assertEqual(obj["apk_path"], "nope.apk")
        self.assertEqual(obj["local"], None)
        self.assertEqual(obj["decision"], {"kind": "no_apk_file"})
        self.assertEqual(obj["suggestion"], "找不到随程序附带的 APK（DroidExtend.apk），这次不改手机端")
        self.assertEqual(self.calls(), ["devices -l", "-s SER123 shell pm path com.droidextend"])
        res_en, obj_en = self.device_json(
            "apk-plan", "--adb", self.fake_adb, "--apk", "nope.apk", "--lang", "en")
        self.assertEqual(obj_en["suggestion"], "No DroidExtend.apk next to the program; leaving the phone alone")


class _OracleAdbCase(_InteropCase):
    """Mixin helpers to drive legacy Adb methods with a stubbed run()."""

    def legacy_adb(self, replies, lang=None):
        if lang:
            host_i18n.set_lang(lang)
        adb = host_adb.Adb(exe="adb")
        self.legacy_calls = []

        def run(*args, **kwargs):
            key = " ".join(str(arg) for arg in args)
            self.legacy_calls.append(key)
            if key not in replies:
                raise AssertionError("legacy Adb.run unexpected command: %r" % key)
            value = replies[key]
            if callable(value):
                return value()
            return value

        adb.run = run
        return adb


class ProbeOracleTests(_OracleAdbCase):
    def setUp(self):
        super().setUp()
        self.require_fake_adb()

    def _probe(self, lines, lang=None, extra=()):
        self.write_rules([("devices -l", adb_reply(lines))])
        args = ["probe", "--adb", self.fake_adb] + list(extra)
        if lang:
            args += ["--lang", lang]
        res, obj = self.device_json(*args)
        old_rows, text = old_devices_rows(lines)
        return res, obj, old_rows, text

    def _probe_human(self, lines, lang=None, extra=()):
        self.write_rules([("devices -l", adb_reply(lines))])
        args = ["probe", "--adb", self.fake_adb] + list(extra)
        if lang:
            args += ["--lang", lang]
        return self.run_device(*args)

    def test_probe_messages_match_legacy(self):
        header = "List of devices attached"
        cases = [
            ("unauthorized", [header, "SER123\tunauthorized"]),
            ("wrong_state_single", [header, "SER123\toffline"]),
            ("wrong_state_many", [header, "A\toffline", "B\trecovery", "C\tweird"]),
            ("no_rows", [header]),
        ]
        for label, lines in cases:
            for lang in (None, "en"):
                res, obj, old_rows, text = self._probe(lines, lang=lang)
                want_lang = "zh" if lang is None else lang
                expected = oracle_probe_message(old_rows, want_lang)
                self.assertEqual(obj["user_message"], expected, "%s/%s" % (label, want_lang))
                self.assertEqual(obj["error"], expected, "%s/%s: error" % (label, want_lang))
                self.assertIs(obj["ok"], False, label)
                self.assertEqual(res.code, 1, label)
                human = self._probe_human(lines, lang=lang)
                self.assertEqual(human.code, 1, label)
                self.assertEqual(human.stderr, "", label)
                self.assertEqual(human.stdout, expected + "\n", "%s: human" % label)
                self.assertEqual(obj["raw"], text, label)
                if label == "unauthorized":
                    self.assertEqual(obj["outcome"], "unauthorized")
                    self.assertEqual([d["serial"] for d in obj["devices"]], ["SER123"])
                elif label == "wrong_state_many":
                    self.assertEqual(obj["outcome"], "wrong_state")
                    self.assertEqual(len(obj["devices"]), 3)
                elif label == "wrong_state_single":
                    self.assertEqual(obj["outcome"], "wrong_state")
                else:
                    self.assertEqual(obj["outcome"], "no_device")
                    self.assertEqual(obj["devices"], [])
        host_i18n.set_lang("zh")

    def test_probe_ready_and_selection(self):
        lines = ["List of devices attached", "SER1\tdevice model:A", "SER123\tdevice model:Pixel_7"]
        res, obj, old_rows, text = self._probe(lines)
        self.assertEqual(res.code, 0)
        self.assertIs(obj["ok"], True)
        self.assertEqual(obj["outcome"], "ready")
        self.assertIsNone(obj["user_message"])
        self.assertIsNone(obj["error"])
        self.assertEqual(obj["device"]["serial"], "SER1")
        self.assertEqual(obj["device"]["label"], "A  [device]  SER1")
        self.assertEqual([d["serial"] for d in obj["devices"]], ["SER1", "SER123"])
        human = self._probe_human(lines)
        self.assertEqual(human.stdout, "A  [device]  SER1\n")
        res, obj, old_rows, text = self._probe(lines, extra=("--serial", "SER123"))
        self.assertEqual(res.code, 0)
        self.assertEqual(obj["device"]["serial"], "SER123")
        self.assertEqual(obj["device"]["label"], "Pixel_7  [device]  SER123")
        self.assertEqual(obj["user_message"], None)
        human = self._probe_human(lines, extra=("--serial", "SER123"))
        self.assertEqual(human.stdout, "Pixel_7  [device]  SER123\n")

    def test_probe_pinned_serial_failures(self):
        lines = ["List of devices attached", "SER123\tdevice model:Pixel_7"]
        res, obj, old_rows, text = self._probe(lines, extra=("--serial", "NOPE"))
        self.assertEqual(res.code, 1)
        self.assertIs(obj["ok"], False)
        self.assertEqual(obj["serial"], "NOPE")
        self.assertEqual(obj["error"], "device operation failed")
        self.assertIn("NOPE", obj["user_message"])
        human = self._probe_human(lines, extra=("--serial", "NOPE"))
        self.assertEqual(human.code, 1)
        self.assertEqual(human.stdout, obj["user_message"] + "\n")
        self.assertEqual(human.stderr.strip(), "device operation failed")
        res_en, obj_en, _, _ = self._probe(lines, lang="en", extra=("--serial", "NOPE"))
        self.assertIn("NOPE", obj_en["user_message"])
        res_off, obj_off, _, _ = self._probe(
            ["List of devices attached", "SER123\toffline"], extra=("--serial", "SER123"))
        self.assertEqual(res_off.code, 1)
        self.assertEqual(obj_off["serial"], "SER123")
        self.assertIn("offline", obj_off["user_message"])
        res_ready, obj_ready, _, _ = self._probe(
            ["List of devices attached", "SER123\tunauthorized"], extra=("--serial", "SER123"))
        self.assertEqual(res_ready.code, 1)
        self.assertIn("SER123", obj_ready["user_message"])

    def test_probe_daemon_banner_and_adb_failure(self):
        lines = ["* daemon not running; starting now at tcp:5037", "* daemon started successfully",
                 "List of devices attached", "SER123\tdevice model:Pixel_7"]
        res, obj, old_rows, _ = self._probe(lines)
        self.assertEqual(res.code, 0)
        self.assertEqual(obj["outcome"], "ready")
        self.assertEqual(obj["device"]["serial"], "SER123")
        self.assertEqual([r["serial"] for r in old_rows], ["List", "SER123"],
                         "legacy parser turns the header into a bogus row after a banner")
        self.assertEqual(old_rows[0]["state"], "?")
        self.assertEqual([d["serial"] for d in obj["devices"]], ["SER123"])
        self.write_rules([("devices -l", adb_reply(["error: device offline"], code=1))])
        res, obj = self.device_json("probe", "--adb", self.fake_adb)
        self.assertEqual(res.code, 1)
        self.assertIs(obj["ok"], False)
        self.assertEqual(obj["outcome"], "adb_failed")
        self.assertEqual(obj["error"], "adb failed (code 1): error: device offline\r\n")
        self.assertEqual(obj["user_message"], "adb 没有应答：" + obj["error"])
        res_en, obj_en = self.device_json("probe", "--adb", self.fake_adb, "--lang", "en")
        self.assertEqual(obj_en["user_message"], "adb did not answer: " + obj["error"])


class InfoOracleTests(_OracleAdbCase):
    PROPS = [
        "[ro.product.manufacturer]: [HUAWEI]",
        "[ro.product.model]: [ANA-AN00]",
        "[ro.product.brand]: [HUAWEI]",
        "[ro.build.version.release]: [12]",
        "[ro.build.version.sdk]: [31]",
        "[ro.build.version.harmonyos]: [2.0.0]",
        "[hw_sc.build.platform.version]: [2.0.0]",
        "[ro.build.version.emui]: [EmotionUI_12.0]",
        "[persist.sys.timezone]: [Asia/Shanghai]",
    ]
    KEYS = {
        "manufacturer": "ro.product.manufacturer",
        "model": "ro.product.model",
        "brand": "ro.product.brand",
        "android_release": "ro.build.version.release",
        "sdk": "ro.build.version.sdk",
        "harmonyos": "ro.build.version.harmonyos",
        "emui": "ro.build.version.emui",
        "hw_sc": "hw_sc.build.platform.version",
    }

    def setUp(self):
        super().setUp()
        self.require_fake_adb()

    def _info(self, prop_lines, lang=None):
        self.write_rules([
            ("devices -l", adb_reply(["List of devices attached", "SER123\tdevice model:ANA-AN00"])),
            ("-s SER123 shell getprop", adb_reply(prop_lines)),
        ])
        args = ["info", "--adb", self.fake_adb]
        if lang:
            args += ["--lang", lang]
        res, obj = self.device_json(*args)
        old_info = self._legacy_info(prop_lines)
        return res, obj, old_info

    def _legacy_info(self, prop_lines):
        text = "".join(line + "\r\n" for line in prop_lines)
        adb = self.legacy_adb({"-s SER123 shell getprop": (0, text)})
        return host_adb.phone_info(adb, "SER123")

    def test_phone_info_and_hints_match_legacy(self):
        for lang in (None, "en"):
            want_lang = "zh" if lang is None else lang
            res, obj, old_info = self._info(self.PROPS, lang=lang)
            self.assertEqual(res.code, 0)
            self.assertEqual(obj["serial"], "SER123")
            self.assertEqual(obj["label"], "ANA-AN00  [device]  SER123")
            for key, prop in self.KEYS.items():
                self.assertEqual(obj["phone_info"][key], old_info.get(prop, ""), "%s/%s" % (key, want_lang))
            self.assertEqual(obj["huawei"], host_adb.is_huawei(old_info))
            self.assertIs(obj["huawei"], True)
            self.assertEqual(obj["describe"], host_adb.describe_phone(old_info, "SER123"))
            host_i18n.set_lang(want_lang)
            self.assertEqual(obj["hints"], host_adb.huawei_hints(), want_lang)
            self.assertEqual(len(obj["hints"]), 5)
            self.assertEqual(self.calls(), ["devices -l", "-s SER123 shell getprop"])
        host_i18n.set_lang("zh")
        for lang in (None, "en"):
            res, obj, old_info = self._info([""], lang=lang)
            self.assertEqual(res.code, 0)
            self.assertEqual(obj["describe"], "SER123")
            self.assertEqual(obj["huawei"], False)
            self.assertEqual(obj["hints"], [])
            self.assertEqual(obj["phone_info"]["manufacturer"], "")

    def test_phone_info_variants_match_legacy(self):
        variants = [
            ("honor", ["[ro.product.manufacturer]: [HONOR]", "[ro.product.model]: [ELP-AN00]",
                       "[ro.build.version.harmonyos]: [HarmonyOS 3.0]"]),
            ("harmony_prop_plain", ["[ro.product.manufacturer]: [HUAWEI]",
                                    "[ro.build.version.harmonyos]: [2.0]"]),
            ("emui", ["[ro.product.manufacturer]: [HUAWEI]", "[ro.product.model]: [P40]",
                      "[ro.build.version.emui]: [EmotionUI_11.0]", "[ro.build.version.release]: [10]",
                      "[ro.build.version.sdk]: [29]"]),
            ("plain_android", ["[ro.product.manufacturer]: [Google]", "[ro.product.model]: [Pixel 7]",
                               "[ro.build.version.release]: [14]", "[ro.build.version.sdk]: [34]"]),
            ("missing_release", ["[ro.product.manufacturer]: [Foo]"]),
            ("empty_values_skipped", ["[ro.product.model]: []", "[ro.product.brand]: [Acme]"]),
            ("duplicates", ["[ro.product.model]: [old]", "[ro.product.model]: [new]"]),
            ("malformed_lines", ["not a prop", "[ro.product.model]: [ M1 ]", "  [ro.product.brand]: [B]  "]),
            ("hw_sc_only", ["[hw_sc.build.platform.version]: [3.1.0]", "[ro.product.model]: [Mate]"]),
        ]
        for label, props in variants:
            res, obj, old_info = self._info(props)
            self.assertEqual(res.code, 0, label)
            for key, prop in self.KEYS.items():
                self.assertEqual(obj["phone_info"][key], old_info.get(prop, ""), "%s/%s" % (label, key))
            self.assertEqual(obj["huawei"], host_adb.is_huawei(old_info), label)
            self.assertEqual(obj["describe"], host_adb.describe_phone(old_info, "SER123"), label)


class ScreenOracleTests(_OracleAdbCase):
    DEVICES = ["List of devices attached", "SER123\tdevice model:Pixel_7"]

    def setUp(self):
        super().setUp()
        self.require_fake_adb()

    WM = "-s SER123 shell wm size"
    WINDOW = "-s SER123 shell dumpsys window displays | grep -m2 -E 'init=|cur='"
    INPUT = "-s SER123 shell dumpsys input | grep -m1 SurfaceOrientation"

    def _check(self, label, wm, window, inp=None):
        def crlf(reply):
            return (reply[0], reply[1].replace("\r\n", "\n").replace("\n", "\r\n"))

        replies = {self.WM: crlf(wm), self.WINDOW: crlf(window)}
        if inp is not None:
            replies[self.INPUT] = crlf(inp)
        old = self.legacy_adb(replies)
        old_display = old.display_info("SER123")
        old_physical = old.physical_size("SER123")
        old_portrait = old.screen_portrait("SER123")
        rules = [
            ("devices -l", adb_reply(self.DEVICES)),
            (self.WM, adb_reply(wm[1].splitlines(), code=wm[0])),
            (self.WINDOW, adb_reply(window[1].splitlines(), code=window[0])),
        ]
        if inp is not None:
            rules.append((self.INPUT, adb_reply(inp[1].splitlines(), code=inp[0])))
        self.write_rules(rules)
        res, obj = self.device_json("screen", "--adb", self.fake_adb, "--serial", "SER123")
        self.assertEqual(res.code, 0, "%s: rc stderr=%r" % (label, res.stderr))
        self.assertEqual(obj["display_info"], old_display, label)
        want_physical = None if old_physical is None else {"width": old_physical[0], "height": old_physical[1]}
        self.assertEqual(obj["physical_size"], want_physical, label)
        self.assertEqual(obj["screen_portrait"], old_portrait, label)

    def test_screen_cases_match_legacy(self):
        cases = [
            ("portrait_cur", (0, "Physical size: 1080x2400\n"), (0, "cur=1080x1920\n"), None),
            ("landscape_cur", (0, "Physical size: 1080x2400\n"), (0, "init=1080x2400 cur=2400x1080\n"), None),
            ("window_rc1_rotation_odd", (0, "Physical size: 1080x2400\n"), (1, ""),
             (0, "SurfaceOrientation: 1\n")),
            ("square_cur_rotation_odd", (0, "Physical size: 1080x2400\n"), (0, "cur=1080x1080\n"),
             (0, "SurfaceOrientation: 1\n")),
            ("square_cur_rotation_even", (0, "Physical size: 1080x2400\n"), (0, "cur=1080x1080\n"),
             (0, "SurfaceOrientation: 0\n")),
            ("cur_unparsable_rotation_2", (0, "Physical size: 1080x2400\n"), (0, "cur=bad\ncur=1080x1080\n"),
             (0, "SurfaceOrientation: 2\n")),
            ("override_after_physical", (0, "Physical size: 1080x2400\nOverride size: 720x1600\n"),
             (0, "cur=2400x1080\n"), None),
            ("override_only", (0, "Override size: 720x1600\n"), (0, "cur=720x1600\n"), None),
            ("bare_size", (0, "1080x2400\n"), (0, "cur=2400x1080\n"), None),
            ("wm_rc1", (1, ""), (0, "cur=2400x1080\n"), None),
            ("rotation_input_rc1", (0, "Physical size: 1080x2400\n"), (1, ""),
             (1, "SurfaceOrientation: 1\n")),
            ("rotation_missing", (0, "Physical size: 1080x2400\n"), (1, ""), (0, "nothing here\n")),
            ("rotation_no_physical", (0, "garbage\n"), (1, ""), (0, "SurfaceOrientation: 3\n")),
            ("physical_zero", (0, "Physical size: 0x2400\n"), (0, "cur=1080x1920\n"), None),
            ("multi_lines", (0, "Physical size: 1080x2400\nOverride size: 1080x2400\n"),
             (0, "init=1080x2400\ncur=1080x2400\n"), None),
        ]
        for label, wm, window, inp in cases:
            self._check(label, wm, window, inp)

    def test_screen_human_output(self):
        self.write_rules([
            ("devices -l", adb_reply(self.DEVICES)),
            (self.WM, adb_reply(["Physical size: 1080x2400"])),
            (self.WINDOW, adb_reply(["cur=2400x1080"])),
        ])
        res = self.run_device("screen", "--adb", self.fake_adb, "--serial", "SER123")
        self.assertEqual(res.code, 0)
        self.assertEqual(res.stderr, "")
        self.assertIn("SER123", res.stdout)
        self.assertIn("Physical size: 1080x2400", res.stdout)
        self.assertIn("1080x2400", res.stdout)


class CliContractTests(_InteropCase):
    def test_help_and_usage_errors(self):
        res = self.run_device("--help")
        self.assertEqual(res.code, 0)
        self.assertIn("device", res.stdout)
        self.assertEqual(res.stderr, "")
        res = self.run_device("devices", "--help")
        self.assertEqual(res.code, 0)
        self.assertTrue(res.stdout.strip() != "")
        res = self.run_device()
        self.assertEqual(res.code, 2)
        self.assertEqual(res.stdout, "")
        self.assertEqual(
            res.stderr,
            "dx-app device: missing subcommand\n\nRun 'dx-app device --help' for usage.\n")
        res = self.run_device("nope")
        self.assertEqual(res.code, 2)
        self.assertEqual(res.stdout, "")
        self.assertIn("unknown subcommand 'nope'", res.stderr)
        self.assertIn("Run 'dx-app device --help' for usage.", res.stderr)
        res = self.run_device("devices", "--bogus")
        self.assertEqual(res.code, 2)
        self.assertEqual(res.stdout, "")
        self.assertEqual(
            res.stderr,
            "dx-app device: unknown option '--bogus'\n\nRun 'dx-app device --help' for usage.\n")
        res = self.run_device("devices", "--bogus", "--json")
        self.assertEqual(res.code, 2)
        self.assertEqual(res.stderr, "")
        obj = self.parse_json(res)
        self.assertEqual(obj, {
            "error": "unknown option '--bogus'",
            "ok": False,
            "user_message": "unknown option '--bogus'",
        })
        self.assertEqual(res.stdout, json.dumps(obj, indent=2, sort_keys=True, ensure_ascii=False) + "\n")

    def test_apk_version_exit_codes_and_env_untouched(self):
        missing = os.path.join(self.work, "nope.apk")
        res = self.run_device("apk-version", "--apk", missing, "--json")
        self.assertEqual(res.code, 1)
        self.assertEqual(res.stderr, "APK file not found\n")
        obj = self.parse_json(res)
        self.assertEqual(obj["ok"], False)
        self.assertEqual(obj["path"], missing)
        self.assertEqual(obj["error"], "APK file not found")
        human = self.run_device("apk-version", "--apk", missing)
        self.assertEqual(human.code, 1)
        self.assertEqual(human.stdout, "unknown\n")
        self.assertEqual(human.stderr, "APK file not found\n")
        apk = self.make_local_apk("app.apk")
        res, obj = self.device_json("apk-version", "--apk", apk)
        self.assertEqual(res.code, 0)
        self.assertEqual(obj["ok"], True)
        self.assertEqual(obj["version_code"], 50)
        self.assertEqual(obj["version_name"], "5.0")
        self.assert_no_side_effects()

    def test_unknown_subcommand_never_touches_files(self):
        for args in (("nope",), ("devices", "--help"), ("--help",)):
            self.run_device(*args)
        self.assert_no_side_effects()
        self.assertEqual(os.listdir(self.root), [])


if __name__ == "__main__":
    unittest.main()
