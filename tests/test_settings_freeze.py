"""Stage 0 configuration freeze tests for DroidExtend 2.4.9.

These tests freeze the 44-key settings.json contract (19 KEYS + 25 EXTRA)
and the consumer behaviour that depends on it. They only write to temporary
directories, never touch the real data folder or the Windows registry, and
deliberately do not import host/webui/main.py: importing it at module level
redirects stdout/stderr into logs/boot.log (main.py:88).
"""
import ast
import codecs
import copy
import json
import os
import sys
import tempfile
import threading
import unittest
from unittest import mock

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_HOST = os.path.join(_ROOT, "host")
_WEBUI = os.path.join(_HOST, "webui")
_WEB = os.path.join(_WEBUI, "web")
for _p in (_HOST, _WEBUI):
    if _p not in sys.path:
        sys.path.insert(0, _p)

import anim
import autostart
import core as core_mod
import i18n
import paths
import privacy
import session as session_mod
import settings as st
import update

FIXTURE = os.path.join(_ROOT, "tests", "fixtures", "settings-2.4.9.json")

# Frozen schema: (key, default, exact type) in declaration order (KEYS then EXTRA).
SCHEMA = (
    # KEYS (19) -- persisted mirror of the streaming cfg fields.
    ("width", 1920, int),
    ("height", 1080, int),
    ("hz", 60, int),
    ("fps", 60, int),
    ("bitrate_mbps", 40, int),
    ("rate_control", "vbr", str),
    ("quality", 20, int),
    ("encoder", "h264_nvenc", str),
    ("preset", "p4", str),
    ("backend", "auto", str),
    ("position", "right", str),
    ("mode", "extend", str),
    ("draw_mouse", True, bool),
    ("install_apk", True, bool),
    ("reinstall_apk", False, bool),
    ("match_phone", True, bool),
    ("pos_x", 0, int),
    ("pos_y", 0, int),
    ("touch", True, bool),
    # EXTRA (25) -- shell / non-cfg settings.
    ("window", "", str),
    ("check_updates", True, bool),
    ("custom_res", "", str),
    ("check_prerelease", False, bool),
    ("language", "auto", str),
    ("privacy_accepted", "", str),
    ("tray_on_close", True, bool),
    ("autostart", False, bool),
    ("update_dir", "", str),
    ("delete_installer", True, bool),
    ("animations", True, bool),
    ("vdd_off_mode", "deep", str),
    ("close_action", "ask", str),
    ("auto_stream", False, bool),
    ("auto_stream_wait", 60, int),
    ("notify", True, bool),
    ("notify_stream", True, bool),
    ("notify_manual", False, bool),
    ("notify_fail", True, bool),
    ("notify_driver", True, bool),
    ("notify_update", True, bool),
    ("notify_apk", True, bool),
    ("notify_misc", True, bool),
    ("pointer_default", False, bool),
    ("update_offered", "", str),
)
EXPECTED_KEYS = tuple(k for k, _d, _t in SCHEMA[:19])
EXPECTED_EXTRA = tuple(k for k, _d, _t in SCHEMA[19:])
EXPECTED_DEFAULTS = {k: d for k, d, _t in SCHEMA}
EXPECTED_TYPES = {k: t for k, _d, t in SCHEMA}
ALL_KEYS = EXPECTED_KEYS + EXPECTED_EXTRA
SESSION_ONLY = ("spatial_aq", "gop", "monitor", "auto_launch")


def canonical(obj):
    return json.dumps(obj, ensure_ascii=False, indent=2, sort_keys=True)


def read_json_file(path):
    with open(path, "r", encoding="utf-8") as f:
        return json.load(f)


def read_text_file(path):
    with open(path, "r", encoding="utf-8") as f:
        return f.read()


class _TempDataDir(unittest.TestCase):
    """Point paths.data_dir at a fresh temp folder and restore it afterwards."""

    def setUp(self):
        super().setUp()
        self._tmpdir = tempfile.TemporaryDirectory(prefix="dx-settings-freeze-")
        self.addCleanup(self._tmpdir.cleanup)
        self._old_data_dir = paths._DATA_DIR
        self.addCleanup(self._restore_data_dir)
        paths.set_data_dir(self._tmpdir.name)

    def _restore_data_dir(self):
        paths._DATA_DIR = self._old_data_dir

    def settings_path(self):
        return os.path.join(self._tmpdir.name, "settings.json")

    def write_text(self, text, rel="settings.json"):
        p = os.path.join(self._tmpdir.name, rel)
        parent = os.path.dirname(p)
        if parent:
            os.makedirs(parent, exist_ok=True)
        with open(p, "w", encoding="utf-8", newline="") as f:
            f.write(text)
        return p

    def write_bytes(self, data, rel="settings.json"):
        p = os.path.join(self._tmpdir.name, rel)
        parent = os.path.dirname(p)
        if parent:
            os.makedirs(parent, exist_ok=True)
        with open(p, "wb") as f:
            f.write(data)
        return p

    def write_json(self, obj, rel="settings.json"):
        return self.write_text(canonical(obj), rel)

    def read_saved(self):
        return read_json_file(self.settings_path())

    def read_saved_text(self):
        return read_text_file(self.settings_path())


# --------------------------------------------------------------------- schema
class SettingsSchemaTest(_TempDataDir):
    def test_key_counts_order_and_uniqueness(self):
        self.assertEqual(len(EXPECTED_KEYS), 19)
        self.assertEqual(len(EXPECTED_EXTRA), 25)
        self.assertEqual(len(ALL_KEYS), 44)
        self.assertEqual(len(set(ALL_KEYS)), 44)
        self.assertEqual(st.KEYS, EXPECTED_KEYS)
        self.assertEqual(st.EXTRA, EXPECTED_EXTRA)
        self.assertEqual(set(st.KEYS) & set(st.EXTRA), set())

    def test_defaults_match_frozen_table(self):
        loaded = st.load()
        self.assertEqual(set(loaded), set(ALL_KEYS))
        self.assertEqual(loaded, EXPECTED_DEFAULTS)
        for k in ALL_KEYS:
            self.assertIs(type(loaded[k]), EXPECTED_TYPES[k], k)
        self.assertEqual(st._EXTRA_DEFAULTS, {k: EXPECTED_DEFAULTS[k] for k in EXPECTED_EXTRA})
        self.assertFalse(os.path.exists(self.settings_path()))

    def test_session_defaults_and_session_only_keys(self):
        self.assertEqual(len(session_mod.DEFAULTS), 23)
        self.assertEqual(set(session_mod.DEFAULTS) & set(EXPECTED_KEYS), set(EXPECTED_KEYS))
        self.assertEqual(set(session_mod.DEFAULTS) - set(EXPECTED_KEYS), set(SESSION_ONLY))
        self.assertEqual(set(session_mod.DEFAULTS) & set(EXPECTED_EXTRA), set())
        for k in EXPECTED_KEYS:
            self.assertEqual(session_mod.DEFAULTS[k], EXPECTED_DEFAULTS[k], k)
        s = session_mod.Session()
        self.assertEqual(s.cfg, session_mod.DEFAULTS)
        self.assertEqual(len(s.cfg), 23)
        for k in SESSION_ONLY:
            self.assertNotIn(k, st.KEYS)
            self.assertNotIn(k, st.EXTRA)

    def test_fixture_is_canonical_full_snapshot(self):
        with open(FIXTURE, "rb") as f:
            raw = f.read()
        self.assertFalse(raw.startswith(codecs.BOM_UTF8))
        text = raw.decode("utf-8")
        self.assertTrue(text.endswith("\n"))
        self.assertEqual(text.replace("\r\n", "\n"), canonical(read_json_file(FIXTURE)) + "\n")
        fixture = read_json_file(FIXTURE)
        self.assertEqual(set(fixture), set(ALL_KEYS))
        for k in ALL_KEYS:
            self.assertIs(type(fixture[k]), EXPECTED_TYPES[k], k)
        selected = {
            "draw_mouse": False,
            "pointer_default": True,
            "vdd_off_mode": "desk",
            "close_action": "tray",
            "update_offered": "2.4.8+2.4.8",
            "window": "1000x700+80+60",
            "position": "custom",
            "pos_x": -120,
            "pos_y": 45,
            "privacy_accepted": "1",
            "auto_stream": True,
            "auto_stream_wait": 90,
            "animations": False,
            "install_apk": True,
            "mode": "extend",
            "update_dir": "",
        }
        for k, v in selected.items():
            self.assertEqual(fixture[k], v, k)
        non_default = [k for k in ALL_KEYS if fixture[k] != EXPECTED_DEFAULTS[k]]
        self.assertGreaterEqual(len(non_default), 30)


# ------------------------------------------------------------------ load/save
class LoadSaveTest(_TempDataDir):
    def test_missing_file_returns_defaults_without_writing(self):
        self.assertEqual(st.load(), EXPECTED_DEFAULTS)
        self.assertEqual(st.where(), st.path())
        self.assertFalse(os.path.exists(self.settings_path()))
        self.assertEqual(os.listdir(self._tmpdir.name), [])

    def test_full_fixture_roundtrip_is_lossless(self):
        fixture = read_json_file(FIXTURE)
        self.write_text(canonical(fixture) + "\n")
        loaded = st.load()
        self.assertEqual(loaded, fixture)
        before = copy.deepcopy(loaded)
        target = st.save(loaded)
        self.assertEqual(target, st.path())
        self.assertEqual(loaded, before)
        text = self.read_saved_text()
        self.assertEqual(text, canonical(fixture))
        self.assertFalse(text.endswith("\n"))
        with open(self.settings_path(), "rb") as f:
            self.assertFalse(f.read().startswith(codecs.BOM_UTF8))
        self.assertEqual(st.load(), fixture)
        self.assertEqual(os.listdir(self._tmpdir.name), ["settings.json"])

    def test_unknown_and_unsupported_keys_are_dropped(self):
        data = dict(EXPECTED_DEFAULTS)
        data.update({
            "pointer_default": True,
            "draw_mouse": False,
            "theme": "light",
            "auto_extra": "--stream",
            "spatial_aq": False,
            "gop": 10,
            "monitor": "PHONE",
            "auto_launch": False,
            "future_key": 1,
            "width": [1],
            "encoder": {"x": 1},
            "touch": None,
        })
        before = copy.deepcopy(data)
        self.assertEqual(st.save(data), st.path())
        self.assertEqual(data, before)
        raw = self.read_saved()
        for k in ("theme", "auto_extra", "spatial_aq", "gop", "monitor",
                  "auto_launch", "future_key", "width", "encoder"):
            self.assertNotIn(k, raw, k)
        self.assertIn("touch", raw)
        self.assertIsNone(raw["touch"])
        loaded = st.load()
        for k in ("theme", "auto_extra", "spatial_aq", "gop", "monitor",
                  "auto_launch", "future_key"):
            self.assertNotIn(k, loaded, k)
        self.assertEqual(loaded["width"], 1920)
        self.assertEqual(loaded["encoder"], "h264_nvenc")
        self.assertFalse(loaded["draw_mouse"])
        self.assertTrue(loaded["pointer_default"])

    def test_save_is_atomic_and_cleans_temp(self):
        self.assertEqual(st.save(dict(EXPECTED_DEFAULTS, pointer_default=True)),
                         st.path())
        self.assertEqual(os.listdir(self._tmpdir.name), ["settings.json"])
        self.assertTrue(os.path.isfile(self.settings_path()))
        self.assertTrue(self.read_saved())

    def test_save_failure_returns_none_and_cleans_temp(self):
        os.mkdir(self.settings_path())
        self.assertIsNone(st.save(dict(EXPECTED_DEFAULTS)))
        self.assertEqual(os.listdir(self._tmpdir.name), ["settings.json"])
        self.assertTrue(os.path.isdir(self.settings_path()))

    def test_bom_and_chinese_roundtrip(self):
        payload = {"language": "zh", "update_dir": "D:/更新 目录",
                   "update_offered": "中文说明", "pointer_default": True}
        data = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.write_bytes(codecs.BOM_UTF8 + data)
        loaded = st.load()
        self.assertEqual(loaded["language"], "zh")
        self.assertEqual(loaded["update_dir"], "D:/更新 目录")
        self.assertEqual(loaded["update_offered"], "中文说明")
        self.write_bytes(data)
        self.assertEqual(st.load()["update_dir"], "D:/更新 目录")
        self.write_bytes(codecs.BOM_UTF8 + data)
        loaded = st.load()
        self.assertEqual(st.save(loaded), st.path())
        with open(self.settings_path(), "rb") as f:
            raw_bytes = f.read()
        self.assertFalse(raw_bytes.startswith(codecs.BOM_UTF8))
        raw_text = raw_bytes.decode("utf-8")
        self.assertIn("更新 目录", raw_text)
        self.assertNotIn("\\u66f4", raw_text)
        self.assertEqual(st.load()["update_dir"], "D:/更新 目录")

    def test_bad_files_fall_back_to_defaults(self):
        bad = ["", "{bad", "[]", "\"just a string\"", "null", "123",
               "{\"width\": 1280", "{\"width\": 1280,}"]
        for i, text in enumerate(bad):
            with self.subTest(case=i):
                self.write_text(text)
                loaded = st.load()
                self.assertEqual(loaded, EXPECTED_DEFAULTS)
                self.assertEqual(self.read_saved_text(), text)
                self.assertFalse(loaded["pointer_default"])
                self.assertTrue(loaded["draw_mouse"])

    def test_bool_int_str_coercion_defects(self):
        self.write_json({
            "check_updates": "false",
            "check_prerelease": "0",
            "autostart": "no",
            "animations": "false",
            "draw_mouse": "false",
            "pointer_default": True,
            "auto_stream": "",
            "touch": 0,
            "notify": None,
            "width": "1280",
            "height": "abc",
            "hz": 90.0,
            "fps": "60",
            "bitrate_mbps": [],
            "pos_x": -5,
            "pos_y": None,
            "auto_stream_wait": "",
            "quality": True,
            "encoder": None,
            "backend": 123,
            "update_offered": True,
            "window": None,
        })
        loaded = st.load()
        # bool(v) makes every non-empty string true, including "false"/"0".
        self.assertTrue(loaded["check_updates"])
        self.assertTrue(loaded["check_prerelease"])
        self.assertTrue(loaded["autostart"])
        self.assertTrue(loaded["animations"])
        self.assertTrue(loaded["draw_mouse"])
        self.assertFalse(loaded["auto_stream"])
        self.assertFalse(loaded["touch"])
        self.assertFalse(loaded["notify"])
        # int(v) accepts numeric strings and floats, skips bad values (default kept).
        self.assertEqual(loaded["width"], 1280)
        self.assertEqual(loaded["height"], 1080)
        self.assertEqual(loaded["hz"], 90)
        self.assertEqual(loaded["fps"], 60)
        self.assertEqual(loaded["bitrate_mbps"], 40)
        self.assertEqual(loaded["pos_x"], -5)
        self.assertEqual(loaded["pos_y"], 0)
        self.assertEqual(loaded["auto_stream_wait"], 60)
        self.assertEqual(loaded["quality"], 1)
        # str(v) turns None/bool/int into the literal strings "None"/"True"/"123".
        self.assertEqual(loaded["encoder"], "None")
        self.assertEqual(loaded["backend"], "123")
        self.assertEqual(loaded["update_offered"], "True")
        self.assertEqual(loaded["window"], "None")

    def test_out_of_range_values_are_not_validated_on_load(self):
        self.write_json({
            "pointer_default": True,
            "width": 99999,
            "height": 1,
            "fps": 0,
            "hz": -1,
            "bitrate_mbps": -10,
            "quality": 999,
            "auto_stream_wait": -1,
            "vdd_off_mode": "desktop",
            "close_action": "explode",
            "position": "below",
            "backend": "ddagrab",
            "language": "fr",
            "draw_mouse": False,
        })
        loaded = st.load()
        for k, v in {
            "width": 99999, "height": 1, "fps": 0, "hz": -1,
            "bitrate_mbps": -10, "quality": 999, "auto_stream_wait": -1,
            "vdd_off_mode": "desktop", "close_action": "explode",
            "position": "below", "backend": "ddagrab", "language": "fr",
            "draw_mouse": False,
        }.items():
            self.assertEqual(loaded[k], v, k)

    def test_pointer_default_migration_semantics(self):
        self.write_json({"draw_mouse": False, "width": 1280})
        loaded = st.load()
        self.assertTrue(loaded["draw_mouse"])
        self.assertTrue(loaded["pointer_default"])
        self.assertEqual(loaded["width"], 1280)

        self.write_json({"draw_mouse": False, "pointer_default": False})
        loaded = st.load()
        self.assertTrue(loaded["draw_mouse"])
        self.assertTrue(loaded["pointer_default"])

        self.write_json({"draw_mouse": False, "pointer_default": True})
        loaded = st.load()
        self.assertFalse(loaded["draw_mouse"])
        self.assertTrue(loaded["pointer_default"])

        self.write_json({})
        loaded = st.load()
        self.assertTrue(loaded["draw_mouse"])
        self.assertTrue(loaded["pointer_default"])

        # Missing or corrupt files return before the migration block.
        os.remove(self.settings_path())
        self.assertEqual(st.load(), EXPECTED_DEFAULTS)
        self.assertFalse(st.load()["pointer_default"])
        self.write_text("{bad")
        loaded = st.load()
        self.assertFalse(loaded["pointer_default"])
        self.assertTrue(loaded["draw_mouse"])

        # Once loaded with the marker, saving keeps both migrated values.
        self.write_json({"draw_mouse": False})
        loaded = st.load()
        self.assertTrue(st.save(loaded))
        saved = self.read_saved()
        self.assertTrue(saved["pointer_default"])
        self.assertTrue(saved["draw_mouse"])
        self.assertTrue(st.load()["pointer_default"])

    def test_first_run_explicit_draw_mouse_false_is_lost(self):
        first = st.load()
        self.assertFalse(first["pointer_default"])
        first["draw_mouse"] = False
        self.assertTrue(st.save(first))
        saved = self.read_saved()
        self.assertFalse(saved["draw_mouse"])
        self.assertFalse(saved["pointer_default"])
        second = st.load()
        self.assertTrue(second["draw_mouse"])
        self.assertTrue(second["pointer_default"])
        self.assertFalse(st.KEYS[0] == "theme")

    def test_migrate_legacy(self):
        old_file = os.path.join(self._tmpdir.name, "legacy", "settings.json")
        os.makedirs(os.path.dirname(old_file))
        with open(old_file, "w", encoding="utf-8") as f:
            f.write("{ \"width\": 1280, \"draw_mouse\": false }")
        messages = []
        with mock.patch.object(st, "LEGACY_FILE", old_file):
            target = st.migrate_legacy(log=messages.append)
            self.assertEqual(target, st.path())
            self.assertEqual(self.read_saved()["width"], 1280)
            self.assertTrue(messages)
            loaded = st.load()
            self.assertEqual(loaded["width"], 1280)
            self.assertTrue(loaded["draw_mouse"])
            self.assertTrue(loaded["pointer_default"])
            # Target now exists: never overwrite it and return None.
            self.write_text("target-marker")
            with open(old_file, "w", encoding="utf-8") as f:
                f.write("{ \"width\": 800 }")
            self.assertIsNone(st.migrate_legacy(log=messages.append))
            self.assertEqual(self.read_saved_text(), "target-marker")
            # No legacy file: nothing to do.
            os.remove(old_file)
            os.remove(self.settings_path())
            self.assertIsNone(st.migrate_legacy())
            self.assertFalse(os.path.exists(self.settings_path()))

    def test_migrate_old_data_dir(self):
        old = os.path.join(self._tmpdir.name, "old-data")
        os.makedirs(old)
        names = ["settings.json", "DroidExtend.log", "vdd_off.log",
                 "vdd_install.log"]
        for name in names:
            with open(os.path.join(old, name), "w", encoding="utf-8") as f:
                f.write("old-" + name)
        with open(os.path.join(old, "ignored.txt"), "w", encoding="utf-8") as f:
            f.write("ignored")
        target = paths.data_dir()
        with open(os.path.join(target, "DroidExtend.log"), "w", encoding="utf-8") as f:
            f.write("keep-target")
        pointer = os.path.join(self._tmpdir.name, "pointer", "data_dir.txt")
        os.makedirs(os.path.dirname(pointer))
        with open(pointer, "wb") as f:
            f.write(codecs.BOM_UTF8 + old.encode("utf-8"))
        messages = []
        with mock.patch.object(paths, "_old_pointer_path", return_value=pointer):
            moved = paths.migrate_old_data_dir(log=messages.append)
            self.assertEqual(moved, ["settings.json", "vdd_off.log",
                                     "vdd_install.log"])
            self.assertEqual(read_text_file(os.path.join(target, "settings.json")),
                             "old-settings.json")
            self.assertEqual(read_text_file(os.path.join(target, "DroidExtend.log")),
                             "keep-target")
            self.assertEqual(read_text_file(os.path.join(target, "vdd_off.log")),
                             "old-vdd_off.log")
            self.assertFalse(os.path.exists(os.path.join(target, "ignored.txt")))
            self.assertFalse(os.path.exists(pointer))
            self.assertTrue(messages)
            self.assertEqual(paths.migrate_old_data_dir(), [])
        # Pointer pointing at the current folder is ignored, pointer still removed.
        with open(pointer, "w", encoding="utf-8") as f:
            f.write(target)
        with mock.patch.object(paths, "_old_pointer_path", return_value=pointer):
            self.assertEqual(paths.migrate_old_data_dir(), [])
            self.assertFalse(os.path.exists(pointer))


# ---------------------------------------------------------------- core config
class _FakeAutostart(object):
    def __init__(self, enabled=True, write_error=None):
        self.enabled_flag = enabled
        self.write_error = write_error
        self.calls = []

    def enabled(self):
        return self.enabled_flag

    def write(self, extra=None):
        self.calls.append(("write", list(extra or [])))
        if self.write_error is not None:
            raise self.write_error
        self.enabled_flag = True
        return "FAKE-COMMAND"

    def remove(self):
        self.calls.append(("remove", []))
        self.enabled_flag = False
        return True


class _FakeNotify(object):
    def __init__(self):
        self.toasts = []

    def toast(self, title, body, log=None):
        self.toasts.append((title, body))


class _FakeUpdate(object):
    def __init__(self, result):
        self.result = result
        self.calls = []

    def check(self, prerelease=False):
        self.calls.append(prerelease)
        return dict(self.result)


class _FakeRepair(object):
    def __init__(self, result=(True, "ok"), error=None):
        self.result = result
        self.error = error
        self.calls = []

    def release_display(self, **kw):
        self.calls.append(kw)
        if self.error is not None:
            raise self.error
        return self.result


class _FakeVdd(object):
    def __init__(self, enabled=True):
        self.enabled = enabled
        self.calls = []
        self.status_calls = 0

    def device_enabled(self):
        return self.enabled

    def set_enabled(self, on, log=None):
        self.calls.append(on)
        self.enabled = on
        return True, ""

    def status(self):
        self.status_calls += 1
        return {"enabled": self.enabled}


class _StubSession(object):
    def __init__(self, vdd_mode):
        self.cfg = {"vdd_off_mode": vdd_mode}
        self.running = False
        self.adb = None

    def shutdown(self):
        pass


class CoreConfigTest(_TempDataDir):
    def _make_core(self, settings=None):
        c = core_mod.Core.__new__(core_mod.Core)
        c.settings = dict(settings) if settings is not None else st.load()
        c.session = session_mod.Session()
        c._lock = threading.RLock()
        c.log_lines = []
        c.log_seq = 0
        c._res_list = ["%dx%d" % r for r in core_mod.RESOLUTIONS]
        c._hz_list = [str(h) for h in core_mod.HZ_CHOICES]
        c._enc_items = ["h264_nvenc", "libx264"]
        c.streaming = False
        c.busy = False
        c.update_info = None
        c.upd_msg = None
        c._upd_busy = False
        c._upd_auto = False
        c._closing = False
        c._auto_begun = False
        c._did_stream = False
        c._run_marker = os.path.join(self._tmpdir.name, ".dx-running")
        c._auto_cancel = threading.Event()
        return c

    def _logs(self, c):
        return [line["m"] for line in c.log_lines]

    def test_theme_is_accepted_in_memory_but_not_persisted(self):
        c = self._make_core()
        self.assertTrue(c._set_field("theme", "light"))
        self.assertEqual(c.settings["theme"], "light")
        self.assertTrue(os.path.exists(self.settings_path()))
        raw = self.read_saved()
        self.assertNotIn("theme", raw)
        self.assertNotIn("theme", st.load())
        fresh = self._make_core(st.load())
        self.assertEqual(fresh.form()["theme"], "auto")
        main_src = read_text_file(os.path.join(_WEBUI, "main.py"))
        bridge_src = read_text_file(os.path.join(_WEBUI, "bridge.py"))
        app_src = read_text_file(os.path.join(_WEB, "app.js"))
        self.assertIn('get("theme", "dark")', main_src)
        self.assertIn('get("theme", "dark")', bridge_src)
        self.assertIn("f.theme === \"light\"", app_src)
        self.assertNotIn("theme", st.KEYS)
        self.assertNotIn("theme", st.EXTRA)
        self.assertNotIn("auto_extra", st.KEYS)
        self.assertNotIn("auto_extra", st.EXTRA)

    def test_bool_fields_take_python_truthiness(self):
        c = self._make_core(EXPECTED_DEFAULTS)
        self.assertTrue(c._set_field("checkUpdates", "false"))
        self.assertTrue(c.settings["check_updates"])
        self.assertTrue(self.read_saved()["check_updates"])
        self.assertTrue(c._set_field("drawMouse", "0"))
        self.assertTrue(c.settings["draw_mouse"])
        self.assertTrue(c._set_field("checkPrerelease", "no"))
        self.assertTrue(c.settings["check_prerelease"])
        self.assertTrue(c._set_field("drawMouse", 0))
        self.assertFalse(c.settings["draw_mouse"])
        self.assertFalse(self.read_saved()["draw_mouse"])
        self.assertTrue(c._set_field("notify", {"master": "false", "fail": "0"}))
        self.assertTrue(c.settings["notify"])
        self.assertTrue(c.settings["notify_fail"])
        self.assertTrue(c._set_field("autoStream", ""))
        self.assertFalse(c.settings["auto_stream"])
        self.assertTrue(c._set_field("autoStream", "false"))
        self.assertTrue(c.settings["auto_stream"])

    def test_numeric_fields_clamp_and_coercion(self):
        c = self._make_core()
        self.assertFalse(c._set_field("w", 159))
        self.assertFalse(os.path.exists(self.settings_path()))
        self.assertEqual(c.settings["width"], 1920)
        self.assertTrue(c._set_field("w", 160))
        self.assertEqual(c.settings["width"], 160)
        self.assertEqual(c.settings["custom_res"], "1")
        self.assertTrue(c._set_field("h", 16384))
        self.assertEqual(c.settings["height"], 16384)
        self.assertFalse(c._set_field("h", 16385))
        self.assertEqual(c.settings["height"], 16384)
        self.assertFalse(c._set_field("w", "abc"))
        self.assertEqual(c.settings["width"], 160)
        self.assertFalse(c._set_field("fps", "abc"))
        self.assertEqual(c.settings["fps"], 60)
        # res bypasses the 160..16384 clamp that w/h enforce.
        self.assertTrue(c._set_field("res", "2560x1440"))
        self.assertEqual((c.settings["width"], c.settings["height"]), (2560, 1440))
        self.assertEqual(c.settings["custom_res"], "")
        self.assertTrue(c._set_field("res", "100x100"))
        self.assertEqual((c.settings["width"], c.settings["height"]), (100, 100))
        # hz/fps/bitrate/quality/posX/posY/autoStreamWait accept any int.
        for field, value, key, expected in [
            ("fps", 0, "fps", 0),
            ("fps", -1, "fps", -1),
            ("fps", 100000, "fps", 100000),
            ("hz", 0, "hz", 0),
            ("bitrate", -5, "bitrate_mbps", -5),
            ("quality", 0, "quality", 0),
            ("autoStreamWait", -3, "auto_stream_wait", -3),
            ("posX", "12", "pos_x", 12),
            ("posY", "-7", "pos_y", -7),
        ]:
            with self.subTest(field=field, value=value):
                self.assertTrue(c._set_field(field, value))
                self.assertEqual(c.settings[key], expected)
        before = self.read_saved()
        self.assertFalse(c._set_field("notARealField", 1))
        self.assertEqual(self.read_saved(), before)
        self.assertNotIn("notARealField", c.settings)

    def test_autostart_sync_and_auto_extra_not_persisted(self):
        fake = _FakeAutostart(enabled=False)
        with mock.patch.dict(sys.modules, {"autostart": fake}):
            c = self._make_core()
            self.assertTrue(c._set_field("autostart", True))
            self.assertEqual(fake.calls[0], ("write", []))
            self.assertEqual(c.settings.get("auto_extra"), "")
            self.assertNotIn("auto_extra", self.read_saved())
            self.assertTrue(c._set_field("autoStream", True))
            self.assertEqual(fake.calls[1], ("write", ["--minimized", "--stream"]))
            self.assertEqual(c.settings["auto_extra"], "--minimized --stream")
            self.assertNotIn("auto_extra", self.read_saved())
            # A new process no longer knows auto_extra and rewrites the task.
            c2 = self._make_core(st.load())
            self.assertTrue(c2.settings["autostart"])
            self.assertTrue(c2.settings["auto_stream"])
            self.assertNotIn("auto_extra", c2.settings)
            c2._sync_autostart()
            self.assertEqual(fake.calls[2], ("write", ["--minimized", "--stream"]))
            self.assertEqual(len(fake.calls), 3)
        # Turning autostart off also turns auto_stream off and removes the task.
        fake2 = _FakeAutostart(enabled=True)
        with mock.patch.dict(sys.modules, {"autostart": fake2}):
            c3 = self._make_core(dict(EXPECTED_DEFAULTS, autostart=True,
                                      auto_stream=True, close_action="tray",
                                      auto_extra="--minimized --stream"))
            self.assertTrue(c3._set_field("autostart", False))
            self.assertFalse(c3.settings["autostart"])
            self.assertFalse(c3.settings["auto_stream"])
            self.assertEqual(c3.settings.get("auto_extra"), "")
            self.assertEqual(fake2.calls, [("remove", [])])
            raw = self.read_saved()
            self.assertNotIn("auto_extra", raw)
            self.assertFalse(raw["autostart"])
            self.assertFalse(raw["auto_stream"])
            self.assertTrue(any("开机后自动开始投屏" in m for m in self._logs(c3)))
        # close_action=tray alone asks for --minimized; matching key avoids a rewrite.
        fake3 = _FakeAutostart(enabled=True)
        with mock.patch.dict(sys.modules, {"autostart": fake3}):
            c4 = self._make_core(dict(EXPECTED_DEFAULTS, autostart=True,
                                      auto_stream=False, close_action="tray",
                                      auto_extra="--minimized"))
            c4._sync_autostart()
            self.assertEqual(fake3.calls, [])
            c4.settings["close_action"] = "quit"
            c4._sync_autostart()
            self.assertEqual(fake3.calls, [("write", [])])
        # Errors are contained and logged.
        fake4 = _FakeAutostart(enabled=True, write_error=RuntimeError("boom"))
        with mock.patch.dict(sys.modules, {"autostart": fake4}):
            c5 = self._make_core(dict(EXPECTED_DEFAULTS, autostart=True,
                                      auto_extra="old"))
            c5._sync_autostart()
            self.assertTrue(any("设置开机自启动失败" in m for m in self._logs(c5)))

    def test_apply_to_cfg_mapping_and_session_only_keys(self):
        fake = _FakeAutostart(enabled=False)
        fixture = read_json_file(FIXTURE)
        with mock.patch.dict(sys.modules, {"autostart": fake}):
            c = self._make_core(fixture)
            c.session.cfg.update({"spatial_aq": False, "gop": 10,
                                  "monitor": "PHONE", "auto_launch": False})
            c.apply_to_cfg()
            cfg = c.session.cfg
            expected = {
                "width": 1920, "height": 1200, "hz": 90, "fps": 30,
                "bitrate_mbps": 12, "rate_control": "cbr", "quality": 26,
                "encoder": "libx264", "preset": "veryfast", "backend": "ffmpeg",
                "position": "custom", "pos_x": -120, "pos_y": 45,
                "draw_mouse": False, "touch": False, "match_phone": False,
                "mode": "extend", "install_apk": True, "reinstall_apk": True,
                "tray_on_close": True, "autostart": True,
                "vdd_off_mode": "desk",
            }
            for k, v in expected.items():
                self.assertEqual(cfg[k], v, k)
            self.assertNotIn("auto_stream", cfg)
            self.assertEqual(cfg["spatial_aq"], False)
            self.assertEqual(cfg["gop"], 10)
            self.assertEqual(cfg["monitor"], "PHONE")
            self.assertEqual(cfg["auto_launch"], False)
            self.assertEqual(fake.calls, [("write", ["--minimized", "--stream"])])
        fake2 = _FakeAutostart(enabled=False)
        with mock.patch.dict(sys.modules, {"autostart": fake2}):
            c2 = self._make_core(dict(EXPECTED_DEFAULTS, install_apk=False,
                                      close_action="quit", mode="mirror",
                                      bitrate_mbps=1, vdd_off_mode=" DEEP ",
                                      autostart=True, auto_stream=True,
                                      draw_mouse=False, touch=False,
                                      match_phone=False, reinstall_apk=True))
            c2.session.cfg.update({"spatial_aq": False, "gop": 7,
                                   "monitor": "M", "auto_launch": False})
            c2.apply_to_cfg()
            cfg = c2.session.cfg
            self.assertEqual(cfg["mode"], "mirror")
            self.assertEqual(cfg["bitrate_mbps"], 1)
            self.assertTrue(cfg["install_apk"])
            self.assertFalse(cfg["tray_on_close"])
            self.assertEqual(cfg["vdd_off_mode"], " DEEP ")
            self.assertTrue(cfg["reinstall_apk"])
            self.assertFalse(cfg["draw_mouse"])
            self.assertFalse(cfg["touch"])
            self.assertFalse(cfg["match_phone"])
            self.assertNotIn("auto_stream", cfg)
            self.assertEqual(cfg["spatial_aq"], False)
            self.assertEqual(cfg["gop"], 7)
            self.assertEqual(cfg["monitor"], "M")
            self.assertEqual(cfg["auto_launch"], False)
        # Runtime edits stay in settings until the next apply_to_cfg/start.
        fake3 = _FakeAutostart(enabled=False)
        with mock.patch.dict(sys.modules, {"autostart": fake3}):
            c3 = self._make_core()
            self.assertEqual(c3.session.cfg["mode"], "extend")
            self.assertTrue(c3._set_field("mode", "mirror"))
            self.assertEqual(c3.session.cfg["mode"], "extend")
            c3.apply_to_cfg()
            self.assertEqual(c3.session.cfg["mode"], "mirror")

    def test_form_defaults_and_normalization(self):
        c = self._make_core({})
        f = c.form()
        self.assertEqual(f["w"], 1920)
        self.assertEqual(f["h"], 1080)
        self.assertEqual(f["res"], "1920x1080")
        self.assertFalse(f["custom"])
        self.assertEqual(f["hz"], 60)
        self.assertEqual(f["fps"], 60)
        self.assertEqual(f["bitrate"], 40)
        self.assertEqual(f["quality"], 20)
        self.assertEqual(f["encoder"], "h264_nvenc")
        self.assertEqual(f["preset"], "p4")
        self.assertEqual(f["rc"], "vbr")
        self.assertEqual(f["backend"], "auto")
        self.assertEqual(f["position"], "right")
        self.assertEqual(f["posX"], 0)
        self.assertEqual(f["posY"], 0)
        self.assertEqual(f["vddOffMode"], "deep")
        self.assertEqual(f["theme"], "auto")
        self.assertEqual(f["language"], "auto")
        self.assertEqual(f["closeAction"], "ask")
        self.assertEqual(f["autoStreamWait"], 60)
        self.assertTrue(f["drawMouse"])
        self.assertTrue(f["touch"])
        self.assertTrue(f["matchPhone"])
        self.assertFalse(f["reinstallApk"])
        self.assertFalse(f["autoStream"])
        self.assertFalse(f["autostart"])
        self.assertTrue(f["checkUpdates"])
        self.assertFalse(f["checkPrerelease"])
        self.assertTrue(f["notify"]["master"])
        self.assertTrue(f["notify"]["fail"])
        self.assertTrue(f["notify"]["driver"])
        self.assertTrue(f["notify"]["update"])
        self.assertTrue(f["notify"]["apk"])
        self.assertFalse(f["notify"]["stream"])
        self.assertFalse(f["notify"]["manual"])
        self.assertFalse(f["notify"]["misc"])
        c2 = self._make_core({
            "vdd_off_mode": "desktop", "position": "below",
            "backend": "ddagrab", "rate_control": "bogus",
            "encoder": "bad-encoder", "preset": "bad-preset",
            "theme": None, "language": " fr ", "close_action": "",
            "draw_mouse": "false", "check_prerelease": "false",
            "notify": "false", "notify_update": 0,
            "width": 1234, "height": 567, "pos_y": None,
        })
        f2 = c2.form()
        self.assertEqual(f2["vddOffMode"], "desk")
        self.assertEqual(f2["position"], "right")
        self.assertEqual(f2["backend"], "auto")
        self.assertEqual(f2["rc"], "vbr")
        self.assertEqual(f2["encoder"], "h264_nvenc")
        self.assertEqual(f2["preset"], "p4")
        self.assertEqual(f2["theme"], "auto")
        self.assertEqual(f2["language"], " fr ")
        self.assertEqual(f2["closeAction"], "ask")
        self.assertTrue(f2["drawMouse"])
        self.assertTrue(f2["checkPrerelease"])
        self.assertTrue(f2["notify"]["master"])
        self.assertFalse(f2["notify"]["update"])
        self.assertEqual(f2["w"], 1234)
        self.assertEqual(f2["h"], 567)
        self.assertFalse(f2["custom"])
        self.assertEqual(f2["posY"], 0)
        c3 = self._make_core({"width": 1234, "height": 567, "custom_res": "1"})
        self.assertTrue(c3.form()["custom"])
        c4 = self._make_core({"encoder": "libx264", "preset": "bogus"})
        self.assertEqual(c4.form()["preset"], "veryfast")
        c5 = self._make_core({"vdd_off_mode": "", "backend": "ffmpeg"})
        self.assertEqual(c5.form()["vddOffMode"], "deep")
        self.assertEqual(c5.form()["backend"], "ffmpeg")

    def test_update_offered_and_notification_gating(self):
        nf = _FakeNotify()
        r = {"latest": "9.9.9", "url": "https://example.invalid/r",
             "pre": False, "notes": "", "setup": None}
        with mock.patch.dict(sys.modules, {"notify": nf}):
            c = self._make_core({"notify": False, "notify_update": True})
            c._update_notify(r, "")
            self.assertEqual(nf.toasts, [])
            c = self._make_core({"notify": True, "notify_update": False})
            c._update_notify(r, "")
            self.assertEqual(nf.toasts, [])
            c = self._make_core({"notify": True, "notify_update": True})
            c._update_notify(r, "")
            self.assertEqual(len(nf.toasts), 1)
            self.assertIn("9.9.9", nf.toasts[0][0])
            nf.toasts.clear()
            c = self._make_core({"notify": False, "notify_fail": True})
            c._auto_notify("t", "b")
            self.assertEqual(nf.toasts, [])
            c = self._make_core({"notify": True, "notify_fail": False})
            c._auto_notify("t", "b")
            self.assertEqual(nf.toasts, [])
            c = self._make_core({"notify": True, "notify_fail": True})
            c._auto_notify("t", "b")
            self.assertEqual(len(nf.toasts), 1)
        nf2 = _FakeNotify()
        upd = _FakeUpdate({"ok": True, "newer": True, "latest": "9.9.9",
                           "url": "https://example.invalid/r", "pre": False,
                           "notes": "", "setup": None})
        with mock.patch.dict(sys.modules, {"notify": nf2, "update": upd}):
            c = self._make_core(dict(EXPECTED_DEFAULTS, check_prerelease=True,
                                     privacy_accepted="1"))
            c._check_update_work(manual=False)
            self.assertEqual(upd.calls, [True])
            self.assertEqual(c.settings["update_offered"], "9.9.9")
            self.assertEqual(self.read_saved()["update_offered"], "9.9.9")
            self.assertEqual(c.update_info["latest"], "9.9.9")
            self.assertEqual(len(nf2.toasts), 1)
            # Second start: toast again, but the window is suppressed.
            c.update_info = None
            c._check_update_work(manual=False)
            self.assertEqual(len(upd.calls), 2)
            self.assertEqual(len(nf2.toasts), 2)
            self.assertIsNone(c.update_info)
            self.assertEqual(c.settings["update_offered"], "9.9.9")
            # While streaming, update_offered is not written and no window opens.
            c2 = self._make_core(dict(EXPECTED_DEFAULTS))
            c2.streaming = True
            c2._check_update_work(manual=False)
            self.assertEqual(c2.settings["update_offered"], "")
            self.assertIsNone(c2.update_info)
            self.assertEqual(len(nf2.toasts), 3)
            # Manual check sets update_info but never update_offered and toasts not.
            nf2.toasts.clear()
            c3 = self._make_core(dict(EXPECTED_DEFAULTS))
            c3._check_update_work(manual=True)
            self.assertEqual(c3.settings["update_offered"], "")
            self.assertEqual(c3.update_info["latest"], "9.9.9")
            self.assertEqual(nf2.toasts, [])
            self.assertEqual(upd.calls[-1], False)
        # Pre-release tag is part of the stored update_offered key.
        upd2 = _FakeUpdate({"ok": True, "newer": True, "latest": "9.9.9",
                            "url": "https://example.invalid/r", "pre": True,
                            "notes": "", "setup": None})
        with mock.patch.dict(sys.modules, {"notify": _FakeNotify(), "update": upd2}):
            with mock.patch.object(i18n, "_LANG", "zh"):
                c4 = self._make_core(dict(EXPECTED_DEFAULTS, check_prerelease=True,
                                          notify=False))
                c4._check_update_work(manual=False)
                self.assertEqual(c4.settings["update_offered"], "9.9.9（测试版）")
        # auto_check_update gates on check_updates and privacy acceptance.
        nf3 = _FakeNotify()
        with mock.patch.dict(sys.modules, {"notify": nf3}):
            c5 = self._make_core(dict(EXPECTED_DEFAULTS, check_updates=False,
                                      privacy_accepted="1"))
            c5.check_update = mock.Mock(return_value=True)
            c5.auto_check_update()
            self.assertFalse(c5.check_update.called)
            self.assertTrue(c5._upd_auto)
            c6 = self._make_core(dict(EXPECTED_DEFAULTS, check_updates=True,
                                      privacy_accepted=""))
            c6.check_update = mock.Mock(return_value=True)
            c6.auto_check_update()
            self.assertFalse(c6.check_update.called)
            c7 = self._make_core(dict(EXPECTED_DEFAULTS, check_updates=True,
                                      privacy_accepted="1"))
            c7.check_update = mock.Mock(return_value=True)
            c7.auto_check_update()
            c7.auto_check_update()
            c7.check_update.assert_called_once_with(manual=False)

    def test_reset_settings_rewrites_defaults_without_autostart_sync(self):
        fixture = read_json_file(FIXTURE)
        fake = _FakeAutostart(enabled=True)
        with mock.patch.dict(sys.modules, {"autostart": fake}):
            c = self._make_core(fixture)
            c.refresh_env = mock.Mock()
            self.assertEqual(st.save(c.settings), st.path())
            self.assertTrue(c.reset_settings())
            self.assertEqual(c.settings, EXPECTED_DEFAULTS)
            self.assertEqual(c.refresh_env.call_count, 1)
            self.assertEqual(fake.calls, [])
            raw = self.read_saved()
            self.assertEqual(set(raw), set(ALL_KEYS))
            for k in ALL_KEYS:
                self.assertEqual(raw[k], EXPECTED_DEFAULTS[k], k)
            self.assertFalse(raw["autostart"])
            self.assertFalse(raw["pointer_default"])
            self.assertTrue(any("设置已重置为默认值" in m for m in self._logs(c)))
            reloaded = st.load()
            self.assertTrue(reloaded["pointer_default"])
            self.assertTrue(reloaded["draw_mouse"])

    def test_prepare_power_off_always_disables_node(self):
        marker = os.path.join(self._tmpdir.name, ".dx-running")
        with open(marker, "w", encoding="utf-8") as f:
            f.write("x")
        repair = _FakeRepair(result=(True, "ok"))
        with mock.patch.dict(sys.modules, {"repair": repair}):
            c = self._make_core({"vdd_off_mode": "desk"})
            c._run_marker = marker
            c.prepare_power_off()
            self.assertEqual(len(repair.calls), 1)
            call = repair.calls[0]
            self.assertTrue(call["disable_node"])
            self.assertTrue(call["fast"])
            self.assertTrue(callable(call["log"]))
            self.assertFalse(os.path.exists(marker))
        with open(marker, "w", encoding="utf-8") as f:
            f.write("x")
        repair2 = _FakeRepair(error=RuntimeError("release failed"))
        with mock.patch.dict(sys.modules, {"repair": repair2}):
            c2 = self._make_core({"vdd_off_mode": "deep"})
            c2._run_marker = marker
            c2.prepare_power_off()
            self.assertTrue(os.path.exists(marker))
            self.assertTrue(any("关机前收拾虚拟屏失败" in m for m in self._logs(c2)))


# --------------------------------------------------------------- session/VDD
class SessionVddConfigTest(_TempDataDir):
    def test_vdd_off_mode_normalization(self):
        cases = [
            (None, "deep"), ("", "deep"), ("deep", "deep"), ("DEEP", "deep"),
            ("desktop", "desktop"), ("desk", "desk"),
            (" deep ", " deep "), (" desktop ", " desktop "),
        ]
        for value, expected in cases:
            with self.subTest(value=value):
                s = session_mod.Session()
                if value is None:
                    s.cfg.pop("vdd_off_mode", None)
                else:
                    s.cfg["vdd_off_mode"] = value
                self.assertEqual(s._vdd_off_mode(), expected)

    def test_shut_vdd_down_only_for_effective_deep(self):
        cases = [
            ("deep", True), ("DEEP", True), ("", True), (None, True),
            ("desktop", False), ("desk", False), (" deep ", False),
            (" desktop ", False), (" Deep ", False),
        ]
        for value, expected_call in cases:
            with self.subTest(value=value):
                s = session_mod.Session()
                if value is None:
                    s.cfg.pop("vdd_off_mode", None)
                else:
                    s.cfg["vdd_off_mode"] = value
                fake = _FakeVdd(enabled=True)
                with mock.patch.dict(sys.modules, {"vdd": fake}):
                    s._shut_vdd_down()
                self.assertEqual(fake.calls, [False] if expected_call else [])
        s = session_mod.Session()
        s.cfg["vdd_off_mode"] = "deep"
        s.skip_vdd_off = True
        fake = _FakeVdd(enabled=True)
        with mock.patch.dict(sys.modules, {"vdd": fake}):
            s._shut_vdd_down()
        self.assertEqual(fake.calls, [])
        s = session_mod.Session()
        for enabled in (False, None):
            fake = _FakeVdd(enabled=enabled)
            with mock.patch.dict(sys.modules, {"vdd": fake}):
                s._shut_vdd_down()
            self.assertEqual(fake.calls, [])

    def test_core_shutdown_raw_vdd_mode_case_mismatch(self):
        cases = [("deep", [False]), ("DEEP", []), ("desk", []), ("desktop", []),
                 (" deep ", [])]
        for mode, expected in cases:
            with self.subTest(mode=mode):
                marker = os.path.join(self._tmpdir.name, ".dx-running")
                with open(marker, "w", encoding="utf-8") as f:
                    f.write("x")
                c = core_mod.Core.__new__(core_mod.Core)
                c.settings = dict(EXPECTED_DEFAULTS)
                c.session = _StubSession(mode)
                c._lock = threading.RLock()
                c.log_lines = []
                c.log_seq = 0
                c.streaming = False
                c.busy = False
                c._did_stream = True
                c._closing = False
                c._run_marker = marker
                fake = _FakeVdd(enabled=True)
                with mock.patch.dict(sys.modules, {"vdd": fake}):
                    c.shutdown()
                self.assertEqual(fake.calls, expected, mode)
                self.assertFalse(os.path.exists(marker))
                self.assertTrue(any("收尾完成" in l["m"] for l in c.log_lines))
        # _did_stream False with no live stream: deep mode does not touch vdd.
        c = core_mod.Core.__new__(core_mod.Core)
        c.settings = dict(EXPECTED_DEFAULTS)
        c.session = _StubSession("deep")
        c._lock = threading.RLock()
        c.log_lines = []
        c.log_seq = 0
        c.streaming = False
        c.busy = False
        c._did_stream = False
        c._closing = False
        c._run_marker = os.path.join(self._tmpdir.name, ".dx-running")
        fake = _FakeVdd(enabled=True)
        with mock.patch.dict(sys.modules, {"vdd": fake}):
            c.shutdown()
        self.assertEqual(fake.calls, [])
        self.assertEqual(fake.status_calls, 0)


# ------------------------------------------------------------------ consumers
class ConsumersTest(_TempDataDir):
    def test_privacy_acceptance_roundtrip(self):
        self.assertEqual(privacy.VERSION, "1")
        self.assertTrue(privacy.needs_accept({}))
        self.assertTrue(privacy.needs_accept({"privacy_accepted": ""}))
        self.assertTrue(privacy.needs_accept({"privacy_accepted": None}))
        self.assertTrue(privacy.needs_accept({"privacy_accepted": "0"}))
        self.assertFalse(privacy.needs_accept({"privacy_accepted": "1"}))
        self.assertTrue(privacy.needs_accept({"privacy_accepted": "2"}))
        data = dict(EXPECTED_DEFAULTS)
        self.assertIs(privacy.accept(data), data)
        self.assertEqual(data["privacy_accepted"], "1")
        self.assertFalse(privacy.needs_accept(data))
        st.save(data)
        self.assertFalse(privacy.needs_accept(st.load()))

    def test_i18n_resolve_contract(self):
        old = i18n.lang()
        self.addCleanup(i18n.set_lang, old)
        with mock.patch.object(i18n, "from_system", return_value="en"):
            self.assertEqual(i18n.resolve("auto"), "en")
            self.assertEqual(i18n.resolve(""), "en")
            self.assertEqual(i18n.resolve(None), "en")
            self.assertEqual(i18n.resolve("zh"), "zh")
            self.assertEqual(i18n.resolve(" ZH "), "zh")
            self.assertEqual(i18n.resolve("en"), "en")
            self.assertEqual(i18n.resolve("EN"), "en")
            self.assertEqual(i18n.resolve("fr"), "en")
        with mock.patch.object(i18n, "from_system", return_value="zh"):
            self.assertEqual(i18n.resolve("fr"), "zh")
            self.assertEqual(i18n.set_lang("auto"), "zh")
        self.assertEqual(i18n.set_lang("en"), "en")
        self.assertEqual(i18n.lang(), "en")
        self.assertTrue(i18n.en())
        with mock.patch.object(i18n, "from_system", return_value="zh"):
            self.assertEqual(i18n.set_lang("bogus"), "zh")
        self.assertEqual(i18n.set_lang("zh"), "zh")
        self.assertFalse(i18n.en())

    def test_update_dir_contract(self):
        fallback = os.path.join(paths.data_dir(), "updates")
        self.assertEqual(os.path.normpath(update.update_dir("")),
                         os.path.normpath(fallback))
        self.assertTrue(os.path.isdir(fallback))
        self.assertEqual(os.path.normpath(update.update_dir("   ")),
                         os.path.normpath(fallback))
        custom = os.path.join(self._tmpdir.name, "custom-updates", "nested")
        self.assertEqual(update.update_dir(custom), custom)
        self.assertTrue(os.path.isdir(custom))
        env_dir = os.path.join(self._tmpdir.name, "env-updates")
        with mock.patch.dict(os.environ, {"DX_UPDATE_TEST_DIR": env_dir}):
            expanded = update.update_dir("%DX_UPDATE_TEST_DIR%")
        if "%DX_UPDATE_TEST_DIR%" in expanded:
            self.fail("environment variable was not expanded: %r" % expanded)
        self.assertEqual(os.path.normpath(expanded), os.path.normpath(env_dir))
        self.assertTrue(os.path.isdir(env_dir))
        blocker = os.path.join(self._tmpdir.name, "blocker-file")
        with open(blocker, "w", encoding="utf-8") as f:
            f.write("x")
        bad = os.path.join(blocker, "child")
        self.assertEqual(os.path.normpath(update.update_dir(bad)),
                         os.path.normpath(fallback))

    def test_autostart_command_contract(self):
        self.assertEqual(autostart.RUN_KEY,
                         r"Software\Microsoft\Windows\CurrentVersion\Run")
        self.assertEqual(autostart.VALUE_NAME, "DroidExtend")
        self.assertEqual(autostart.TASK_NAME, "DroidExtend")
        fake_dir = os.path.join(self._tmpdir.name, "py")
        os.makedirs(fake_dir)
        fake_py = os.path.join(fake_dir, "python.exe")
        fake_pyw = os.path.join(fake_dir, "pythonw.exe")
        for p in (fake_py, fake_pyw):
            with open(p, "w", encoding="utf-8") as f:
                f.write("")
        app = os.path.join(_HOST, "webui", "main.py")
        with mock.patch.object(sys, "executable", fake_py):
            with mock.patch.object(sys, "frozen", False, create=True):
                cmd = autostart.command(["--minimized", "--stream"])
                self.assertEqual(cmd, '"%s" "%s" "--minimized" "--stream"' % (fake_pyw, app))
                self.assertEqual(autostart.command(), '"%s" "%s"' % (fake_pyw, app))
            os.remove(fake_pyw)
            with mock.patch.object(sys, "frozen", False, create=True):
                self.assertEqual(autostart.command(["--stream"]),
                                 '"%s" "%s" "--stream"' % (fake_py, app))
        with mock.patch.object(sys, "executable", fake_py):
            with mock.patch.object(sys, "frozen", True, create=True):
                self.assertEqual(autostart.command(["--minimized", "--stream"]),
                                 '"%s" "--minimized" "--stream"' % fake_py)
                self.assertEqual(autostart.command(), '"%s"' % fake_py)
        src = read_text_file(os.path.join(_HOST, "autostart.py"))
        self.assertIn('"/SC", "ONLOGON"', src)
        self.assertIn('"/RL", "HIGHEST"', src)

    def test_animations_contract_and_webui_has_no_consumer(self):
        self.assertEqual(anim.KEY, "animations")
        self.assertIn("animations", st.EXTRA)
        with mock.patch.object(anim, "system_allows", return_value=True) as sys_ok:
            self.assertTrue(anim.allowed({}))
            self.assertTrue(anim.allowed({"animations": True}))
            self.assertFalse(anim.allowed({"animations": False}))
            self.assertEqual(sys_ok.call_count, 2)
        with mock.patch.object(anim, "system_allows", return_value=False):
            self.assertFalse(anim.allowed({}))
            self.assertFalse(anim.allowed({"animations": True}))
            self.assertFalse(anim.allowed({"animations": False}))
        for dirpath, _dirs, files in os.walk(_WEBUI):
            for name in files:
                if not name.endswith(".py"):
                    continue
                src = read_text_file(os.path.join(dirpath, name))
                self.assertNotIn("import anim", src, name)
                self.assertNotIn("from anim", src, name)
                self.assertNotIn("migrate_legacy", src, name)
                self.assertNotIn("migrate_old_data_dir", src, name)
                self.assertNotIn("clean_old_temp", src, name)
        legacy = read_text_file(os.path.join(_HOST, "app.py"))
        self.assertIn("import anim", legacy)
        self.assertIn("migrate_old_data_dir", legacy)

    def test_main_geometry_via_ast_and_bridge_guards(self):
        main_path = os.path.join(_WEBUI, "main.py")
        tree = ast.parse(read_text_file(main_path))
        ns = {}
        fn = None
        for node in tree.body:
            if isinstance(node, ast.Assign):
                for target in node.targets:
                    if isinstance(target, ast.Name) and target.id in ("DESIGN_W", "DESIGN_H"):
                        ns[target.id] = ast.literal_eval(node.value)
                    elif isinstance(target, ast.Tuple) and node.value is not None:
                        try:
                            values = ast.literal_eval(node.value)
                        except (ValueError, TypeError):
                            continue
                        for elem, val in zip(target.elts, values):
                            if isinstance(elem, ast.Name) and elem.id in ("DESIGN_W", "DESIGN_H"):
                                ns[elem.id] = val
            if isinstance(node, ast.FunctionDef) and node.name == "_geometry":
                fn = node
        self.assertIsNotNone(fn, "_geometry not found in main.py")
        self.assertEqual(ns.get("DESIGN_W"), 1000)
        self.assertEqual(ns.get("DESIGN_H"), 640)
        mod = ast.Module(body=[fn], type_ignores=[])
        ast.fix_missing_locations(mod)
        exec(compile(mod, main_path, "exec"), ns)
        geometry = ns["_geometry"]
        self.assertEqual(geometry({"window": "1000x700+80+60"}, 1.0),
                         (80, 60, 1000, 700, True))
        self.assertEqual(geometry({"window": "1000x700+-120+45"}, 1.0),
                         (-120, 45, 1000, 700, True))
        self.assertEqual(geometry({"window": "400x300+0+0"}, 1.0),
                         (0, 0, 400, 300, True))
        self.assertEqual(geometry({"window": "8000x6000+1+2"}, 1.0),
                         (1, 2, 8000, 6000, True))
        for spec in ("399x300+0+0", "400x299+0+0", "8001x6000+0+0",
                     "8000x6001+0+0", "1000x700", "1000x700+abc",
                     "1000x700+1+2+3", "axb+1+2", "", "garbage", None):
            with self.subTest(spec=spec):
                self.assertEqual(geometry({"window": spec}, 1.0),
                                 (None, None, 1000, 640, False))
        self.assertEqual(geometry({}, 1.25), (None, None, 1250, 800, False))
        bridge = read_text_file(os.path.join(_WEBUI, "bridge.py"))
        self.assertIn("400 <= ww <= 8000 and 300 <= hh <= 6000", bridge)
        self.assertIn('spec = "%dx%d+%d+%d" % (ww, hh, x, y)', bridge)
        self.assertIn('settings.get("close_action", "ask")', bridge)
        self.assertIn('settings.get("theme", "dark")', bridge)
        self.assertIn("self._save_geom()", bridge)
        main_src = read_text_file(main_path)
        self.assertIn('get("theme", "dark")', main_src)
        app_src = read_text_file(os.path.join(_WEB, "app.js"))
        self.assertNotIn("save_settings", app_src)
        self.assertIn('call("act", "set"', app_src)
        self.assertNotIn("main", sys.modules)
        self.assertNotIn("window", sys.modules)


if __name__ == "__main__":
    unittest.main()
