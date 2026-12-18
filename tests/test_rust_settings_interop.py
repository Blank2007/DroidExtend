"""Stage 1 Rust settings interoperability tests (dx-app <-> host/settings.py).

Run with::

    python -B -m unittest discover -s tests -t .

The tests execute a *copy* of the built dx-app binary from a temporary directory
outside the workspace: in the staged sandbox the workspace copy cannot write
outside the workspace (os error 5).  Every subprocess gets an isolated
environment (DROIDEXTEND_HOME, USERPROFILE, HOME, LOCALAPPDATA, TEMP, TMP) and
explicit --data-dir / --config / --legacy-settings paths, so the real user data
directory is never read or written.  If no dx-app binary is available the tests
are skipped instead of failing CI without a Rust build.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_HOST = os.path.join(_ROOT, "host")
_WEBUI = os.path.join(_HOST, "webui")
for _p in (_HOST, _WEBUI):
    if _p not in sys.path:
        sys.path.insert(0, _p)

import paths as host_paths  # noqa: E402  (needs _HOST on sys.path)
import settings as host_settings  # noqa: E402

FIXTURE = os.path.join(_ROOT, "tests", "fixtures", "settings-2.4.9.json")
with open(FIXTURE, "r", encoding="utf-8") as _fixture_file:
    FIXTURE_SETTINGS = json.load(_fixture_file)

FROZEN_KEYS = tuple(host_settings.KEYS) + tuple(host_settings.EXTRA)
# schema_version + the 44 frozen keys + theme + auto_extra (dx-core KNOWN_KEYS).
RUST_KNOWN_KEYS = ("schema_version",) + FROZEN_KEYS + ("theme", "auto_extra")


def _find_dx_app():
    """DX_APP_BIN wins; then the debug and release cargo outputs."""
    candidates = []
    for env_name in ("DX_APP_BIN", "DX_APP_EXE"):
        override = os.environ.get(env_name)
        if override:
            candidates.append(override)
    candidates.extend([
        os.path.join(_ROOT, "rust", "target", "debug", "dx-app.exe"),
        os.path.join(_ROOT, "rust", "target", "release", "dx-app.exe"),
    ])
    for candidate in candidates:
        if candidate and os.path.isfile(candidate):
            return os.path.abspath(candidate)
    return None


DX_APP = _find_dx_app()
SKIP_REASON = "dx-app binary not found; build the rust workspace or set DX_APP_BIN"


def _expected_identity(binary):
    """Read the version/stage printed by the binary under test.

    Stage 1 is a fixed baseline, but the workspace version and stage advance
    with every phase, so hard-coding them here makes the interoperability
    suite fail after a version bump.  The binary is the single source of truth.
    """
    if not binary:
        return "3.0.0-beta.10", 7, "gui-app-integration"
    proc = subprocess.run(
        [binary, "--version"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=30,
        check=False,
    )
    line = proc.stdout.strip()
    match = re.fullmatch(r"DroidExtend (\S+) \(stage (\d+): ([^)]+)\)", line)
    if proc.returncode != 0 or not match:
        raise RuntimeError(f"cannot parse dx-app --version output: {line!r}")
    return match.group(1), int(match.group(2)), match.group(3)


EXPECTED_VERSION, EXPECTED_STAGE, EXPECTED_STAGE_NAME = _expected_identity(DX_APP)
EXPECTED_VERSION_LINE = (
    f"DroidExtend {EXPECTED_VERSION} (stage {EXPECTED_STAGE}: {EXPECTED_STAGE_NAME})"
)


def _read_bytes(path):
    with open(path, "rb") as handle:
        return handle.read()


def _write_bytes(path, data):
    parent = os.path.dirname(path)
    if parent:
        os.makedirs(parent, exist_ok=True)
    with open(path, "wb") as handle:
        handle.write(data)


def _write_json(path, obj, trailing_newline=False):
    text = json.dumps(obj, ensure_ascii=False, indent=2, sort_keys=True)
    if trailing_newline:
        text += "\n"
    _write_bytes(path, text.encode("utf-8"))


def _tree(root):
    """Snapshot every file (bytes) and directory under root."""
    snapshot = {}
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames.sort()
        for name in sorted(filenames):
            path = os.path.join(dirpath, name)
            rel = os.path.relpath(path, root).replace(os.sep, "/")
            snapshot[rel] = _read_bytes(path)
        for name in sorted(dirnames):
            path = os.path.join(dirpath, name)
            rel = os.path.relpath(path, root).replace(os.sep, "/") + "/"
            snapshot[rel] = b"<dir>"
    return snapshot


def _same_path(left, right):
    return os.path.normcase(os.path.normpath(left)) == os.path.normcase(os.path.normpath(right))


def _isolated_env(data_dir, profile, local_app_data, temp_dir):
    env = dict(os.environ)
    env["DROIDEXTEND_HOME"] = data_dir
    env["USERPROFILE"] = profile
    env["HOME"] = profile
    env["LOCALAPPDATA"] = local_app_data
    env["TEMP"] = temp_dir
    env["TMP"] = temp_dir
    return env


def _issue_codes(report):
    return [issue["code"] for issue in report["issues"]]


def _issue_keys(report, code):
    return [issue["key"] for issue in report["issues"] if issue["code"] == code]


class _DxAppCase(unittest.TestCase):
    """Shared fixture: copied exe, work dir, and an untouched guard user tree."""

    def setUp(self):
        super().setUp()
        self.tmp = tempfile.mkdtemp(prefix="dx-rust-settings-interop-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.work = os.path.join(self.tmp, "work")
        os.makedirs(self.work)
        bin_dir = os.path.join(self.tmp, "bin")
        os.makedirs(bin_dir)
        self.exe = os.path.join(bin_dir, "dx-app.exe")
        shutil.copy2(DX_APP, self.exe)
        # Sentinels that a default-mode run would read, migrate or overwrite.
        self.guard = os.path.join(self.tmp, "guard")
        guard_data = os.path.join(self.guard, "data")
        guard_profile = os.path.join(self.guard, "profile")
        guard_local = os.path.join(self.guard, "localappdata")
        guard_temp = os.path.join(self.guard, "temp")
        guard_old = os.path.join(self.guard, "olddata")
        for path in (guard_data, guard_profile, guard_local, guard_temp, guard_old,
                     os.path.join(guard_profile, ".droidextend"),
                     os.path.join(guard_local, "DroidExtend")):
            os.makedirs(path, exist_ok=True)
        sentinel = b'{"width": 777, "sentinel": "guard"}'
        _write_bytes(os.path.join(guard_data, "settings.json"), sentinel)
        _write_bytes(os.path.join(guard_profile, ".droidextend", "settings.json"), sentinel)
        _write_bytes(os.path.join(guard_old, "settings.json"), sentinel)
        _write_bytes(os.path.join(guard_local, "DroidExtend", "data_dir.txt"),
                     guard_old.encode("utf-8"))
        _write_bytes(os.path.join(guard_temp, "droidextend_update"), b"guard")
        self._guard_before = _tree(self.guard)
        self.env = _isolated_env(guard_data, guard_profile, guard_local, guard_temp)

    def tearDown(self):
        self.assertEqual(_tree(self.guard), self._guard_before,
                         "dx-app touched the isolated guard/user directories")
        super().tearDown()

    def run_dx(self, args, env=None):
        proc = subprocess.run(
            [self.exe, *args],
            cwd=self.work,
            env=self.env if env is None else env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=60,
        )
        return (proc.returncode, proc.stdout.decode("utf-8", "replace"),
                proc.stderr.decode("utf-8", "replace"))

    def run_json(self, args, expect_code=0, env=None):
        code, stdout, stderr = self.run_dx(["--json", *args], env=env)
        self.assertEqual(code, expect_code,
                         "args=%r\nstdout=%s\nstderr=%s" % (args, stdout, stderr))
        return json.loads(stdout), stderr

    def python_load(self, data_dir):
        """Read settings.json through the old Python host loader, isolated."""
        old = host_paths._DATA_DIR
        try:
            host_paths.set_data_dir(data_dir)
            return host_settings.load()
        finally:
            host_paths._DATA_DIR = old

    def python_save(self, data_dir, data):
        """Write settings.json through the old Python host saver, isolated."""
        old = host_paths._DATA_DIR
        try:
            host_paths.set_data_dir(data_dir)
            return host_settings.save(data)
        finally:
            host_paths._DATA_DIR = old

    def assert_canonical_json_file(self, path):
        raw = _read_bytes(path)
        self.assertFalse(raw.startswith(b"\xef\xbb\xbf"), "unexpected UTF-8 BOM")
        self.assertNotIn(b"\r\n", raw, "unexpected CRLF")
        self.assertFalse(raw.endswith(b"\n"), "unexpected trailing newline")
        text = raw.decode("utf-8")
        obj = json.loads(text)
        self.assertEqual(
            text,
            json.dumps(obj, ensure_ascii=False, indent=2, sort_keys=True),
            "settings.json is not canonical sorted pretty JSON",
        )
        return obj

    def sandbox(self, name):
        root = os.path.join(self.tmp, name)
        dirs = {key: os.path.join(root, key)
                for key in ("data", "profile", "localappdata", "temp", "olddata")}
        for path in dirs.values():
            os.makedirs(path, exist_ok=True)
        return root, dirs


@unittest.skipUnless(DX_APP, SKIP_REASON)
class DxAppSettingsInteropTests(_DxAppCase):
    def test_legacy_migration_writes_v1_file_readable_by_old_python(self):
        legacy_dir = os.path.join(self.work, "legacy")
        os.makedirs(legacy_dir)
        legacy = os.path.join(legacy_dir, "settings.json")
        shutil.copyfile(FIXTURE, legacy)
        legacy_bytes = _read_bytes(legacy)
        data_dir = os.path.join(self.work, "data")
        target = os.path.join(data_dir, "settings.json")
        report, stderr = self.run_json([
            "--data-dir", data_dir, "--config", target, "--legacy-settings", legacy,
        ])
        self.assertEqual(stderr, "")
        self.assertIs(report["ok"], True)
        self.assertEqual(report["version"], EXPECTED_VERSION)
        self.assertEqual(report["stage"], EXPECTED_STAGE)
        self.assertEqual(report["stage_name"], EXPECTED_STAGE_NAME)
        self.assertTrue(_same_path(report["data_dir"], data_dir))
        self.assertTrue(_same_path(report["settings_path"], target))
        self.assertTrue(_same_path(report["log_path"],
                                         os.path.join(data_dir, "DroidExtend.log")))
        self.assertIs(report["log_written"], True)
        self.assertIsNone(report["log_error"])
        self.assertEqual(report["source"], "file")
        self.assertIs(report["read_only"], False)
        self.assertEqual(report["schema_version"], 1)
        self.assertEqual(report["known_keys"], 47)
        self.assertIsNone(report["old_data_migration"])
        self.assertIsNone(report["temp_cleanup"])
        self.assertIsNone(report["saved"])
        migration = report["legacy_migration"]
        self.assertIsNotNone(migration)
        self.assertTrue(_same_path(migration["legacy_path"], legacy))
        self.assertTrue(_same_path(migration["target_path"], target))
        self.assertIs(migration["migrated"], True)
        self.assertIsNone(migration["skipped_reason"])
        self.assertIn("legacy_migrated",
                      [issue["code"] for issue in migration["issues"]])
        # The migrated target is schema v1, so loading it again reports no issues;
        # the legacy_migrated issue is on the migration outcome above.
        self.assertEqual(report["issues"], [])
        # The legacy file is kept byte-for-byte; the target is a new v1 file.
        self.assertEqual(_read_bytes(legacy), legacy_bytes)
        self.assertTrue(os.path.isfile(target))
        obj = self.assert_canonical_json_file(target)
        self.assertEqual(len(obj), 47)
        self.assertEqual(set(obj), set(RUST_KNOWN_KEYS))
        self.assertEqual(obj["schema_version"], 1)
        self.assertEqual(obj["theme"], "auto")
        self.assertEqual(obj["auto_extra"], "")
        for key in FROZEN_KEYS:
            self.assertEqual(obj[key], FIXTURE_SETTINGS[key], key)
        self.assertEqual(report["settings"], obj)
        log_text = _read_bytes(os.path.join(data_dir, "DroidExtend.log")).decode("utf-8")
        self.assertIn(EXPECTED_VERSION_LINE, log_text)
        self.assertIn("legacy migration:", log_text)
        self.assertIn("settings loaded:", log_text)
        # The old Python host reads the Rust-written v1 file to the fixture values.
        loaded = self.python_load(data_dir)
        self.assertEqual(loaded, FIXTURE_SETTINGS)
        self.assertEqual(set(loaded), set(FROZEN_KEYS))
        self.assertIs(loaded["draw_mouse"], False)
        self.assertIs(loaded["pointer_default"], True)
        self.assertEqual(loaded["window"], "1000x700+80+60")
        self.assertEqual(loaded["custom_res"], "1")
        self.assertEqual(loaded["update_offered"], "2.4.8+2.4.8")
        self.assertEqual(loaded["position"], "custom")
        self.assertEqual(loaded["pos_x"], -120)
        self.assertEqual(loaded["pos_y"], 45)
        for key in ("schema_version", "theme", "auto_extra"):
            self.assertNotIn(key, loaded)

    def test_legacy_migration_is_skipped_when_target_exists(self):
        legacy_dir = os.path.join(self.work, "legacy")
        os.makedirs(legacy_dir)
        legacy = os.path.join(legacy_dir, "settings.json")
        shutil.copyfile(FIXTURE, legacy)
        data_dir = os.path.join(self.work, "data")
        target = os.path.join(data_dir, "settings.json")
        existing = dict(FIXTURE_SETTINGS)
        existing.update({"schema_version": 1, "width": 1280})
        _write_json(target, existing)
        target_bytes = _read_bytes(target)
        legacy_bytes = _read_bytes(legacy)
        report, stderr = self.run_json([
            "--data-dir", data_dir, "--config", target, "--legacy-settings", legacy,
        ])
        self.assertEqual(stderr, "")
        migration = report["legacy_migration"]
        self.assertIsNotNone(migration)
        self.assertIs(migration["migrated"], False)
        self.assertEqual(migration["skipped_reason"], "target settings file already exists")
        self.assertEqual(migration["issues"], [])
        self.assertEqual(_read_bytes(target), target_bytes)
        self.assertEqual(_read_bytes(legacy), legacy_bytes)
        self.assertEqual(report["source"], "file")
        self.assertEqual(report["settings"]["width"], 1280)
        self.assertEqual(report["issues"], [])

    def test_old_python_save_then_rust_save_then_old_python_read(self):
        cfg = dict(FIXTURE_SETTINGS)
        cfg.update({
            "width": 1600, "height": 900, "hz": 144, "fps": 120,
            "bitrate_mbps": 25, "rate_control": "cbr", "quality": 30,
            "encoder": "hevc_nvenc", "preset": "p5", "backend": "ddagrab",
            "position": "below", "mode": "mirror", "draw_mouse": True,
            "install_apk": False, "reinstall_apk": True, "match_phone": False,
            "pos_x": 15, "pos_y": -25, "touch": True,
            "window": "1280x720+12+34", "check_updates": True, "custom_res": "2",
            "check_prerelease": False, "language": "zh", "privacy_accepted": "2",
            "tray_on_close": True, "autostart": False, "update_dir": "D:/updates",
            "delete_installer": True, "animations": True, "vdd_off_mode": "desk",
            "close_action": "quit", "auto_stream": False, "auto_stream_wait": 5,
            "notify": True, "notify_stream": True, "notify_manual": False,
            "notify_fail": True, "notify_driver": True, "notify_update": False,
            "notify_apk": True, "notify_misc": False, "pointer_default": True,
            "update_offered": "3.0.0-beta.1",
        })
        self.assertEqual(set(cfg), set(FROZEN_KEYS))
        old_dir = os.path.join(self.work, "oldpy")
        saved_path = self.python_save(old_dir, cfg)
        self.assertEqual(saved_path, os.path.join(old_dir, "settings.json"))
        old_bytes = _read_bytes(saved_path)
        old_obj = json.loads(old_bytes.decode("utf-8"))
        self.assertEqual(set(old_obj), set(FROZEN_KEYS))
        self.assertFalse(old_bytes.startswith(b"\xef\xbb\xbf"))
        self.assertFalse(old_bytes.endswith(b"\n"))
        self.assertEqual(old_obj, cfg)
        data_dir = os.path.join(self.work, "data")
        report, stderr = self.run_json([
            "--data-dir", data_dir, "--config", saved_path, "--save",
        ])
        self.assertEqual(stderr, "")
        self.assertIs(report["ok"], True)
        self.assertEqual(report["source"], "file")
        self.assertIs(report["read_only"], False)
        self.assertEqual(report["schema_version"], 1)
        self.assertEqual(_issue_codes(report), ["legacy_migrated"])
        self.assertIsNone(report["legacy_migration"])
        saved = report["saved"]
        self.assertIsNotNone(saved)
        self.assertTrue(_same_path(saved["path"], saved_path))
        self.assertTrue(_same_path(saved["backup_path"], saved_path + ".bak"))
        main_bytes = _read_bytes(saved_path)
        self.assertEqual(saved["bytes_written"], len(main_bytes))
        self.assertEqual(_read_bytes(saved_path + ".bak"), old_bytes)
        obj = self.assert_canonical_json_file(saved_path)
        self.assertEqual(len(obj), 47)
        self.assertEqual(set(obj), set(RUST_KNOWN_KEYS))
        self.assertEqual(obj["schema_version"], 1)
        self.assertEqual(obj["theme"], "auto")
        self.assertEqual(obj["auto_extra"], "")
        for key in FROZEN_KEYS:
            self.assertEqual(obj[key], cfg[key], key)
        self.assertEqual(report["settings"], obj)
        loaded = self.python_load(old_dir)
        self.assertEqual(loaded, cfg)
        self.assertEqual(set(loaded), set(FROZEN_KEYS))
        self.assertIs(loaded["draw_mouse"], True)
        self.assertIs(loaded["pointer_default"], True)
        self.assertEqual(loaded["window"], "1280x720+12+34")
        self.assertEqual(loaded["update_dir"], "D:/updates")
        self.assertEqual(loaded["position"], "below")
        self.assertEqual(loaded["pos_x"], 15)
        self.assertEqual(loaded["pos_y"], -25)
        leftovers = [name for name in os.listdir(old_dir) if name.startswith(".settings-")]
        self.assertEqual(leftovers, [])

    def test_save_writes_backup_and_canonical_v1_file(self):
        cfg_dir = os.path.join(self.work, "cfgdir")
        target = self.python_save(cfg_dir, dict(FIXTURE_SETTINGS))
        old_bytes = _read_bytes(target)
        data_dir = os.path.join(self.work, "data")
        report, stderr = self.run_json([
            "--data-dir", data_dir, "--config", target, "--save",
        ])
        self.assertEqual(stderr, "")
        saved = report["saved"]
        self.assertIsNotNone(saved)
        self.assertTrue(_same_path(saved["path"], target))
        self.assertTrue(_same_path(saved["backup_path"], target + ".bak"))
        self.assertEqual(_read_bytes(target + ".bak"), old_bytes)
        obj = self.assert_canonical_json_file(target)
        self.assertEqual(set(obj), set(RUST_KNOWN_KEYS))
        self.assertEqual(obj["schema_version"], 1)
        self.assertEqual(obj["theme"], "auto")
        self.assertEqual(obj["auto_extra"], "")
        self.assertEqual(saved["bytes_written"], len(_read_bytes(target)))
        backup_obj = json.loads(_read_bytes(target + ".bak").decode("utf-8"))
        self.assertEqual(set(backup_obj), set(FROZEN_KEYS))
        self.assertEqual(backup_obj, FIXTURE_SETTINGS)
        # A second, read-only run sees the saved v1 file without issues.
        report2, stderr2 = self.run_json(["--data-dir", data_dir, "--config", target])
        self.assertEqual(stderr2, "")
        self.assertEqual(report2["issues"], [])
        self.assertEqual(report2["settings"], obj)
        self.assertIsNone(report2["saved"])

    def test_unknown_keys_and_extra_fields_survive_save(self):
        payload = dict(FIXTURE_SETTINGS)
        payload.update({"schema_version": 1, "theme": "dark", "auto_extra": "extra-marker"})
        unknowns = {
            "future_key": {"nested": {"list": [1, 2.5, "\u4e09", True, None], "flag": False}},
            "spatial_aq": True,
            "gop": 30,
            "monitor": {"index": 2, "name": "screen"},
            "auto_launch": False,
        }
        payload.update(unknowns)
        cfg_dir = os.path.join(self.work, "cfgdir")
        cfg_path = os.path.join(cfg_dir, "settings.json")
        _write_json(cfg_path, payload, trailing_newline=True)
        before = _read_bytes(cfg_path)
        data_dir = os.path.join(self.work, "data")
        report, stderr = self.run_json([
            "--data-dir", data_dir, "--config", cfg_path, "--save",
        ])
        self.assertEqual(stderr, "")
        self.assertIs(report["ok"], True)
        self.assertEqual(report["source"], "file")
        self.assertIs(report["read_only"], False)
        self.assertEqual(report["schema_version"], 1)
        codes = _issue_codes(report)
        self.assertEqual(codes.count("unknown_key_preserved"), len(unknowns))
        self.assertEqual(sorted(_issue_keys(report, "unknown_key_preserved")),
                         sorted(unknowns))
        self.assertNotIn("legacy_migrated", codes)
        settings = report["settings"]
        self.assertEqual(set(settings), set(RUST_KNOWN_KEYS) | set(unknowns))
        self.assertEqual(settings["schema_version"], 1)
        self.assertEqual(settings["theme"], "dark")
        self.assertEqual(settings["auto_extra"], "extra-marker")
        for key, value in unknowns.items():
            self.assertEqual(settings[key], value, key)
        saved = report["saved"]
        self.assertIsNotNone(saved)
        self.assertTrue(_same_path(saved["backup_path"], cfg_path + ".bak"))
        raw_obj = self.assert_canonical_json_file(cfg_path)
        self.assertEqual(set(raw_obj), set(RUST_KNOWN_KEYS) | set(unknowns))
        self.assertEqual(raw_obj["schema_version"], 1)
        self.assertEqual(raw_obj["theme"], "dark")
        self.assertEqual(raw_obj["auto_extra"], "extra-marker")
        for key, value in unknowns.items():
            self.assertEqual(raw_obj[key], value, key)
        self.assertNotIn("extra", raw_obj)
        nested = raw_obj["future_key"]["nested"]
        self.assertIsInstance(nested["list"][0], int)
        self.assertEqual(nested["list"][1], 2.5)
        self.assertEqual(nested["list"][2], "\u4e09")
        self.assertIs(nested["list"][3], True)
        self.assertIsNone(nested["list"][4])
        self.assertIs(nested["flag"], False)
        self.assertEqual(_read_bytes(cfg_path + ".bak"), before)

    def test_corrupt_main_restores_valid_backup_with_quarantine(self):
        data_dir = os.path.join(self.work, "data")
        main = os.path.join(data_dir, "settings.json")
        backup = main + ".bak"
        corrupt_bytes = b'{ "schema_version": 1, "width": 1920, '
        backup_obj = dict(FIXTURE_SETTINGS)
        backup_obj.update({"schema_version": 1, "theme": "light",
                           "auto_extra": "from-backup", "width": 1280, "height": 720})
        _write_bytes(main, corrupt_bytes)
        _write_json(backup, backup_obj)
        backup_bytes = _read_bytes(backup)
        report, stderr = self.run_json(["--data-dir", data_dir, "--config", main])
        self.assertEqual(stderr, "")
        self.assertIs(report["ok"], True)
        self.assertEqual(report["source"], "backup")
        self.assertIs(report["read_only"], False)
        self.assertEqual(report["schema_version"], 1)
        codes = _issue_codes(report)
        self.assertEqual(codes[0], "corrupt_quarantined")
        self.assertIn("backup_restored", codes)
        self.assertIsNone(report["issues"][0]["key"])
        quarantined = sorted(name for name in os.listdir(data_dir)
                             if name.startswith("settings.json.corrupt-"))
        self.assertEqual(len(quarantined), 1)
        self.assertEqual(_read_bytes(os.path.join(data_dir, quarantined[0])),
                         corrupt_bytes)
        self.assertEqual(_read_bytes(main), corrupt_bytes)
        self.assertEqual(_read_bytes(backup), backup_bytes)
        settings = report["settings"]
        self.assertEqual(settings["width"], 1280)
        self.assertEqual(settings["height"], 720)
        self.assertEqual(settings["theme"], "light")
        self.assertEqual(settings["auto_extra"], "from-backup")
        self.assertIs(settings["draw_mouse"], False)
        self.assertIs(settings["pointer_default"], True)

    def test_corrupt_main_and_invalid_backup_falls_back_to_defaults(self):
        data_dir = os.path.join(self.work, "data")
        main = os.path.join(data_dir, "settings.json")
        backup = main + ".bak"
        corrupt_bytes = b"not json at all\n"
        backup_bytes = b"{broken"
        _write_bytes(main, corrupt_bytes)
        _write_bytes(backup, backup_bytes)
        report, stderr = self.run_json(["--data-dir", data_dir, "--config", main])
        self.assertEqual(stderr, "")
        self.assertIs(report["ok"], True)
        self.assertEqual(report["source"], "corrupt_fallback")
        self.assertIs(report["read_only"], False)
        self.assertEqual(report["schema_version"], 1)
        codes = _issue_codes(report)
        self.assertEqual(codes[0], "corrupt_quarantined")
        self.assertIn("backup_rejected", codes)
        settings = report["settings"]
        self.assertEqual(len(settings), 47)
        self.assertEqual(settings["width"], 1920)
        self.assertEqual(settings["height"], 1080)
        self.assertEqual(settings["hz"], 60)
        self.assertEqual(settings["fps"], 60)
        self.assertEqual(settings["theme"], "auto")
        self.assertEqual(settings["auto_extra"], "")
        self.assertIs(settings["draw_mouse"], True)
        self.assertIs(settings["pointer_default"], False)
        self.assertEqual(_read_bytes(main), corrupt_bytes)
        self.assertEqual(_read_bytes(backup), backup_bytes)
        quarantined = sorted(name for name in os.listdir(data_dir)
                             if name.startswith("settings.json.corrupt-"))
        self.assertEqual(len(quarantined), 1)
        self.assertEqual(_read_bytes(os.path.join(data_dir, quarantined[0])),
                         corrupt_bytes)

    def test_higher_schema_is_read_only_and_save_fails_without_changes(self):
        payload = dict(FIXTURE_SETTINGS)
        payload.update({"schema_version": 99, "width": 1600,
                        "future_key": {"keep": [1, "\u4e8c", False]}})
        cfg_dir = os.path.join(self.work, "cfgdir")
        main = os.path.join(cfg_dir, "settings.json")
        _write_json(main, payload, trailing_newline=True)
        before = _read_bytes(main)
        data_dir = os.path.join(self.work, "data")
        report, stderr = self.run_json(["--data-dir", data_dir, "--config", main])
        self.assertEqual(stderr, "")
        self.assertIs(report["ok"], True)
        self.assertIs(report["read_only"], True)
        self.assertEqual(report["schema_version"], 99)
        self.assertEqual(report["source"], "file")
        codes = _issue_codes(report)
        self.assertEqual(codes[0], "higher_schema_read_only")
        self.assertEqual(_issue_keys(report, "higher_schema_read_only"),
                         ["schema_version"])
        self.assertIn("unknown_key_preserved", codes)
        self.assertEqual(_issue_keys(report, "unknown_key_preserved"), ["future_key"])
        settings = report["settings"]
        self.assertEqual(settings["schema_version"], 99)
        self.assertEqual(settings["width"], 1600)
        self.assertEqual(settings["future_key"], {"keep": [1, "\u4e8c", False]})
        self.assertEqual(_read_bytes(main), before)
        self.assertFalse(os.path.exists(main + ".bak"))
        self.assertEqual(os.listdir(cfg_dir), ["settings.json"])
        # --save must fail with exit code 1 and leave the file untouched.
        code, stdout, stderr = self.run_dx([
            "--json", "--data-dir", data_dir, "--config", main, "--save",
        ])
        self.assertEqual(code, 1)
        self.assertTrue(stderr.startswith("dx-app: "), stderr)
        self.assertIn("read-only", stderr)
        error = json.loads(stdout)
        self.assertIs(error["ok"], False)
        self.assertIn("read-only", error["error"])
        self.assertEqual(error["version"], EXPECTED_VERSION)
        self.assertEqual(error["stage"], EXPECTED_STAGE)
        self.assertEqual(error["stage_name"], EXPECTED_STAGE_NAME)
        self.assertEqual(_read_bytes(main), before)
        self.assertEqual(os.listdir(cfg_dir), ["settings.json"])

    def test_usage_errors_exit_2_and_leave_target_untouched(self):
        cfg_dir = os.path.join(self.work, "cfgdir")
        main = os.path.join(cfg_dir, "settings.json")
        _write_json(main, dict(FIXTURE_SETTINGS))
        before = _read_bytes(main)
        cases = [
            ["--definitely-unknown"],
            ["positional-arg"],
            ["--config"],
            ["--config", main, "--save", "--bogus"],
        ]
        for args in cases:
            code, stdout, stderr = self.run_dx(["--json", *args])
            self.assertEqual(code, 2, args)
            self.assertEqual(stdout, "", args)
            self.assertTrue(stderr.startswith("dx-app: "), stderr)
            self.assertIn("USAGE:", stderr, args)
        self.assertEqual(_read_bytes(main), before)
        self.assertFalse(os.path.exists(main + ".bak"))
        self.assertEqual(os.listdir(cfg_dir), ["settings.json"])

    def test_runtime_error_exits_1_and_leaves_target_untouched(self):
        cfg_dir = os.path.join(self.work, "cfgdir")
        main = os.path.join(cfg_dir, "settings.json")
        _write_json(main, dict(FIXTURE_SETTINGS))
        before = _read_bytes(main)
        blocker = os.path.join(self.work, "blocker")
        _write_bytes(blocker, b"not a directory")
        code, stdout, stderr = self.run_dx([
            "--json", "--data-dir", blocker, "--config", main, "--save",
        ])
        self.assertEqual(code, 1)
        self.assertTrue(stderr.startswith("dx-app: "), stderr)
        error = json.loads(stdout)
        self.assertIs(error["ok"], False)
        self.assertIn("cannot create data directory", error["error"])
        self.assertEqual(error["version"], EXPECTED_VERSION)
        self.assertEqual(_read_bytes(main), before)
        self.assertFalse(os.path.exists(main + ".bak"))
        self.assertEqual(os.listdir(cfg_dir), ["settings.json"])

    def test_version_and_help(self):
        code, stdout, stderr = self.run_dx(["--version"])
        self.assertEqual(code, 0)
        self.assertEqual(stderr, "")
        self.assertEqual(stdout.strip(), EXPECTED_VERSION_LINE)
        code, stdout, stderr = self.run_dx(["--version", "--json"])
        self.assertEqual(code, 0)
        self.assertEqual(stderr, "")
        value = json.loads(stdout)
        self.assertIs(value["ok"], True)
        self.assertEqual(value["version"], EXPECTED_VERSION)
        self.assertEqual(value["stage"], EXPECTED_STAGE)
        self.assertEqual(value["stage_name"], EXPECTED_STAGE_NAME)
        self.assertIsInstance(value["stage_summary"], str)
        self.assertTrue(value["stage_summary"])
        for args in (["--help"], ["-h"]):
            code, stdout, stderr = self.run_dx(args)
            self.assertEqual(code, 0)
            self.assertEqual(stderr, "")
            self.assertIn("USAGE:", stdout)
            self.assertIn("--legacy-settings", stdout)


@unittest.skipUnless(DX_APP, SKIP_REASON)
class DxAppDefaultStartupInteropTests(_DxAppCase):
    def test_default_startup_migrates_old_data_cleans_temp_and_migrates_legacy(self):
        _root, dirs = self.sandbox("default-full")
        legacy_dir = os.path.join(dirs["profile"], ".droidextend")
        os.makedirs(legacy_dir)
        legacy = os.path.join(legacy_dir, "settings.json")
        shutil.copyfile(FIXTURE, legacy)
        pointer_dir = os.path.join(dirs["localappdata"], "DroidExtend")
        os.makedirs(pointer_dir)
        pointer = os.path.join(pointer_dir, "data_dir.txt")
        _write_bytes(pointer, dirs["olddata"].encode("utf-8"))
        _write_bytes(os.path.join(dirs["olddata"], "DroidExtend.log"), b"old log line\n")
        _write_bytes(os.path.join(dirs["olddata"], "vdd_off.log"), b"old vdd off\n")
        stale_names = ["droidextend_update", "droidextend_vdd_elevate.ps1"]
        for name in stale_names:
            _write_bytes(os.path.join(dirs["temp"], name), b"stale")
        keep_temp = os.path.join(dirs["temp"], "unrelated.txt")
        _write_bytes(keep_temp, b"keep me")
        env = _isolated_env(dirs["data"], dirs["profile"], dirs["localappdata"],
                            dirs["temp"])
        report, stderr = self.run_json([], expect_code=0, env=env)
        self.assertEqual(stderr, "")
        self.assertIs(report["ok"], True)
        self.assertTrue(_same_path(report["data_dir"], dirs["data"]))
        self.assertTrue(_same_path(report["settings_path"],
                                         os.path.join(dirs["data"], "settings.json")))
        self.assertTrue(_same_path(report["log_path"],
                                         os.path.join(dirs["data"], "DroidExtend.log")))
        self.assertIs(report["log_written"], True)
        old = report["old_data_migration"]
        self.assertIsNotNone(old)
        self.assertTrue(_same_path(old["pointer_path"], pointer))
        self.assertTrue(_same_path(old["source_dir"], dirs["olddata"]))
        self.assertTrue(_same_path(old["target_dir"], dirs["data"]))
        self.assertEqual(old["moved"], ["DroidExtend.log", "vdd_off.log"])
        self.assertEqual(old["skipped_missing"], ["settings.json", "vdd_install.log"])
        self.assertEqual(old["skipped_existing"], [])
        self.assertEqual(old["failed"], [])
        self.assertIs(old["pointer_removed"], True)
        self.assertIsNone(old["pointer_error"])
        self.assertFalse(os.path.exists(pointer))
        self.assertTrue(os.path.isfile(os.path.join(dirs["olddata"], "DroidExtend.log")))
        self.assertTrue(os.path.isfile(os.path.join(dirs["data"], "DroidExtend.log")))
        cleanup = report["temp_cleanup"]
        self.assertIsNotNone(cleanup)
        self.assertTrue(_same_path(cleanup["temp_dir"], dirs["temp"]))
        self.assertEqual(cleanup["removed"], stale_names)
        self.assertEqual(cleanup["failed"], [])
        for name in stale_names:
            self.assertFalse(os.path.exists(os.path.join(dirs["temp"], name)))
        self.assertTrue(os.path.isfile(keep_temp))
        migration = report["legacy_migration"]
        self.assertIsNotNone(migration)
        self.assertIs(migration["migrated"], True)
        self.assertTrue(_same_path(migration["legacy_path"], legacy))
        self.assertTrue(_same_path(migration["target_path"],
                                         os.path.join(dirs["data"], "settings.json")))
        self.assertEqual(_read_bytes(legacy), _read_bytes(FIXTURE))
        self.assertEqual(report["source"], "file")
        self.assertEqual(report["issues"], [])
        self.assertIn("legacy_migrated",
                      [issue["code"] for issue in migration["issues"]])
        self.assertIsNone(report["saved"])
        loaded = self.python_load(dirs["data"])
        self.assertEqual(loaded, FIXTURE_SETTINGS)
        self.assertIs(loaded["draw_mouse"], False)
        self.assertIs(loaded["pointer_default"], True)
        log_text = _read_bytes(os.path.join(dirs["data"], "DroidExtend.log")).decode("utf-8")
        self.assertIn("old log line", log_text)
        self.assertIn("dx-app ===", log_text)

    def test_default_startup_creates_schema_v1_defaults_when_missing(self):
        _root, dirs = self.sandbox("default-empty")
        env = _isolated_env(dirs["data"], dirs["profile"], dirs["localappdata"],
                            dirs["temp"])
        report, stderr = self.run_json([], expect_code=0, env=env)
        self.assertEqual(stderr, "")
        self.assertIs(report["ok"], True)
        self.assertEqual(report["source"], "missing")
        self.assertIs(report["read_only"], False)
        self.assertEqual(report["schema_version"], 1)
        self.assertEqual(report["issues"], [])
        old = report["old_data_migration"]
        self.assertIsNotNone(old)
        self.assertIsNone(old["pointer_path"])
        self.assertEqual(old["moved"], [])
        self.assertIs(old["pointer_removed"], False)
        cleanup = report["temp_cleanup"]
        self.assertIsNotNone(cleanup)
        self.assertTrue(_same_path(cleanup["temp_dir"], dirs["temp"]))
        self.assertEqual(cleanup["removed"], [])
        self.assertEqual(cleanup["failed"], [])
        migration = report["legacy_migration"]
        self.assertIsNotNone(migration)
        self.assertIs(migration["migrated"], False)
        self.assertEqual(migration["skipped_reason"], "legacy settings file not found")
        self.assertTrue(_same_path(migration["legacy_path"],
                                         os.path.join(dirs["profile"], ".droidextend",
                                                      "settings.json")))
        target = os.path.join(dirs["data"], "settings.json")
        saved = report["saved"]
        self.assertIsNotNone(saved)
        self.assertTrue(_same_path(saved["path"], target))
        self.assertIsNone(saved["backup_path"])
        obj = self.assert_canonical_json_file(target)
        self.assertEqual(len(obj), 47)
        self.assertEqual(set(obj), set(RUST_KNOWN_KEYS))
        self.assertEqual(saved["bytes_written"], len(_read_bytes(target)))
        self.assertEqual(obj["schema_version"], 1)
        self.assertEqual(obj["theme"], "auto")
        self.assertEqual(obj["auto_extra"], "")
        self.assertEqual(obj["width"], 1920)
        self.assertEqual(obj["height"], 1080)
        self.assertEqual(obj["hz"], 60)
        self.assertEqual(obj["fps"], 60)
        self.assertEqual(obj["bitrate_mbps"], 40)
        self.assertEqual(obj["quality"], 20)
        self.assertEqual(obj["auto_stream_wait"], 60)
        self.assertEqual(obj["pos_x"], 0)
        self.assertEqual(obj["pos_y"], 0)
        self.assertIs(obj["draw_mouse"], True)
        self.assertIs(obj["install_apk"], True)
        self.assertIs(obj["reinstall_apk"], False)
        self.assertIs(obj["match_phone"], True)
        self.assertIs(obj["touch"], True)
        self.assertIs(obj["check_updates"], True)
        self.assertIs(obj["check_prerelease"], False)
        self.assertIs(obj["tray_on_close"], True)
        self.assertIs(obj["autostart"], False)
        self.assertIs(obj["delete_installer"], True)
        self.assertIs(obj["animations"], True)
        self.assertIs(obj["auto_stream"], False)
        self.assertIs(obj["notify"], True)
        self.assertIs(obj["notify_stream"], True)
        self.assertIs(obj["notify_manual"], False)
        self.assertIs(obj["notify_fail"], True)
        self.assertIs(obj["notify_driver"], True)
        self.assertIs(obj["notify_update"], True)
        self.assertIs(obj["notify_apk"], True)
        self.assertIs(obj["notify_misc"], True)
        self.assertIs(obj["pointer_default"], False)
        self.assertEqual(obj["rate_control"], "vbr")
        self.assertEqual(obj["encoder"], "h264_nvenc")
        self.assertEqual(obj["preset"], "p4")
        self.assertEqual(obj["backend"], "auto")
        self.assertEqual(obj["position"], "right")
        self.assertEqual(obj["mode"], "extend")
        self.assertEqual(obj["vdd_off_mode"], "deep")
        self.assertEqual(obj["close_action"], "ask")
        self.assertEqual(obj["language"], "auto")
        for key in ("window", "custom_res", "privacy_accepted", "update_dir",
                    "update_offered"):
            self.assertEqual(obj[key], "", key)
        # Old Python defaults for the same empty data directory agree on all 44 keys,
        # except pointer_default: host/settings.py load() re-applies its one-time
        # pointer migration to any file whose pointer_default is falsy, so it flips
        # pointer_default to True in memory for the v1 defaults file.
        empty_dir = os.path.join(self.work, "python-defaults")
        expected = self.python_load(empty_dir)
        self.assertIs(expected["pointer_default"], False)
        expected_after_read = dict(expected)
        expected_after_read["pointer_default"] = True
        loaded = self.python_load(dirs["data"])
        self.assertEqual(loaded, expected_after_read)
        log_path = os.path.join(dirs["data"], "DroidExtend.log")
        self.assertTrue(os.path.isfile(log_path))
        log_text = _read_bytes(log_path).decode("utf-8")
        self.assertIn("dx-app ===", log_text)


if __name__ == "__main__":
    unittest.main()
