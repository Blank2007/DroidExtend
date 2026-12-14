# DroidExtend Configuration Compatibility Freeze (Stage 0 / 2.4.9)

> Stage 0 baseline document (2026-12-15). Chinese version: [配置兼容冻结清单.md](配置兼容冻结清单.md). This document freezes the 44-key `settings.json` contract, load/save semantics, Session mapping, data-directory migration chain, 35 passing test vectors, and Rust schema v1 migration recommendations. All evidence comes from the current `rust-rewrite` branch source and tests; it adds no new measurements and changes no source code.

## 0. Scope, Evidence, and Freeze Findings

- Frozen surface: `host/settings.py` (44-key whitelist and load/save), `host/session.py`, `host/webui/core.py`, `host/webui/main.py`, `host/webui/bridge.py`, `host/paths.py`, `host/autostart.py`, `host/update.py`, plus `tests/test_settings_freeze.py` and `tests/fixtures/settings-2.4.9.json`.
- Line numbers are from the workspace at writing time and paths are repo-relative. Source code is read-only; this document only adds two documentation files.
- Key counts: `KEYS` 19 + `EXTRA` 25 = 44; type distribution bool 21 / int 9 / str 14; no top-level float, list, or dict keys.
- Finding 1: `load()` performs only whitelist filtering and narrow type conversion, with no range or enum validation. Unknown keys, `theme`, `auto_extra`, and session-only keys are ignored on read and dropped on save.
- Finding 2: `save()` writes only scalar values from `KEYS + EXTRA` using an atomic write (`mkstemp` + `fsync` + `os.replace`), UTF-8 without BOM, `ensure_ascii=False`, `indent=2`, `sort_keys=True`, and no trailing newline.
- Finding 3: the `pointer_default` migration runs only after the file parses as a dict; missing or corrupt files return defaults without migration; an explicit `draw_mouse=false` on first run is flipped back to true by the next load.
- Finding 4: legacy layout migration (`~/.droidextend`, `%LOCALAPPDATA%/DroidExtend/data_dir.txt`, old TEMP leftovers) is wired only into the abandoned `host/app.py:4810-4814`; the WebUI entry point `host/webui/main.py` never calls it, so the upgrade chain is broken at the current entry point.
- Finding 5: `theme`/`auto_extra` exist only in memory; `spatial_aq`/`gop`/`monitor`/`auto_launch` exist only in `Session.cfg`; `Core._set_field` links `autostart`/`autoStream`/`closeAction` to `_sync_autostart`.

## 1. Frozen 44-Key Table for settings.json

### 1.1 Column Conventions

- Type: Python runtime type; `_TYPES` is derived from `DEFAULTS` (19 KEYS) and `_EXTRA_DEFAULTS` (25 EXTRA) (`host/settings.py:147-148`).
- Default: the value returned by `st.load()` when the file is missing; identical to `EXPECTED_DEFAULTS` (`tests/test_settings_freeze.py:41-88`).
- Source / consumer: write and read sites; `file:line` is the current workspace line, symbol names are stable anchors.
- Range / normalization: actual behavior after layering `load()`, `Core.form()`, `Core._set_field()`, and `Core.apply_to_cfg()`; "none" means no validation.
- UI editable: whether the new WebUI (`host/webui/` and `host/webui/web/app.js`) has a writable control; "indirect" means derived from the window frame or resolution parser.
- Persistence: `st.save()` whitelist/scalar rules and write timing; every key goes through the same atomic write; unless noted, "whitelist-persisted".

### 1.2 KEYS (19, persisted and mirrored into session.cfg)

| Key | Type | Default | Source / consumer | Range / normalization | UI editable | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| `width` | int | `1920` | `session.py:29` DEFAULTS; `core.py:407` apply_to_cfg; `core.py:272` form; `session.py:383,738` | load only `int(v)`; w field 160..16384; `res` parse is not clamped | yes (w / res) | whitelist-persisted |
| `height` | int | `1080` | `session.py:30`; `core.py:408`; `core.py:273`; `session.py:384,739` | load only `int(v)`; h field 160..16384; `res` is not clamped | yes (h / res) | whitelist-persisted |
| `hz` | int | `60` | `session.py:31`; `core.py:409`; `session.py:385,740` | load only `int(v)`; set accepts any int, no range | yes | whitelist-persisted |
| `fps` | int | `60` | `session.py:32`; `core.py:410`; `session.py:1085-1105` `_wanted_fps` | load only `int(v)`; set accepts any int; runtime uses `min(want, panel hz)` | yes | whitelist-persisted |
| `bitrate_mbps` | int | `40` | `session.py:38`; `core.py:411,430,674-676`; `capture.py:976,1010` | load only `int(v)`; extend applies `max(·,4)`; link-speed test may lower it | yes | whitelist-persisted |
| `rate_control` | str | `"vbr"` | `session.py:39`; `core.py:412`; `capture.py:1092` | UI only vbr/cbr, invalid displays as vbr; apply maps empty to vbr; set verbatim | yes | whitelist-persisted |
| `quality` | int | `20` | `session.py:40`; `core.py:413`; `capture.py:977,1093` | load only `int(v)`; set accepts any int; apply `int(v or 20)` maps 0 to 20 | yes | whitelist-persisted |
| `encoder` | str | `"h264_nvenc"` | `session.py:41`; `core.py:414`; `core.py:277-279,357-361`; `capture.py:879,1005` | load only `str(v)`; form falls back by available encoders; set/apply verbatim | yes | whitelist-persisted |
| `preset` | str | `"p4"` | `session.py:42`; `core.py:415`; `core.py:294-297`; `capture.py:1105-1146` | load only `str(v)`; set verbatim; changing encoder resets to preset-table fallback veryfast/p4 | yes | whitelist-persisted |
| `backend` | str | `"auto"` | `session.py:43`; `core.py:416`; `capture.py:1173-1272` `start` | cfg accepts auto/native/ffmpeg/ddagrab/gdigrab; form displays ddagrab/gdigrab as auto; apply verbatim | yes (dropdown only auto/native/ffmpeg) | whitelist-persisted |
| `position` | str | `"right"` | `session.py:48`; `core.py:417`; `session.py:156-174` | cfg accepts right/left/above/below/custom; UI only right/left/custom; apply verbatim | yes | whitelist-persisted |
| `mode` | str | `"extend"` | `session.py:47`; `core.py:423`; `session.py:329` | extend/mirror; set/apply verbatim str | yes | whitelist-persisted |
| `draw_mouse` | bool | `True` | `session.py:44`; `core.py:420`; `capture.py:995,1021` | load `bool(v)`; `pointer_default` migration may force True | yes | whitelist-persisted |
| `install_apk` | bool | `True` | `session.py:52` (default only); `core.py:424` always True; `core.py:964`; legacy `app.py:761,3321` writes True | load `bool(v)`; never read anywhere in the repo; apply always writes True | no (no WebUI field; legacy Tk had one) | whitelist-persisted |
| `reinstall_apk` | bool | `False` | `session.py:53`; `core.py:425`; `session.py:883-886` | load `bool(v)`; apply `bool` | yes | whitelist-persisted |
| `match_phone` | bool | `True` | `session.py:56`; `core.py:422`; `session.py:386,741,1064` | load `bool(v)`; apply `bool` | yes | whitelist-persisted |
| `pos_x` | int | `0` | `session.py:49`; `core.py:418`; `session.py:165` | load only `int(v)`; set accepts any int; form/apply `or 0` | yes | whitelist-persisted |
| `pos_y` | int | `0` | `session.py:50`; `core.py:419`; `session.py:165` | same as `pos_x` | yes | whitelist-persisted |
| `touch` | bool | `True` | `session.py:55`; `core.py:421`; `session.py:956,1547` | load `bool(v)`; apply `bool` | yes | whitelist-persisted |

### 1.3 EXTRA (25, shell / non-cfg keys)

| Key | Type | Default | Source / consumer | Range / normalization | UI editable | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| `window` | str | `""` | `main.py:485-503` `_geometry`; `bridge.py:173-188` `_save_geom`; `main.py:568,622-631` | format `WxH+X+Y`, negative coords written as `+-N`; W 400..8000, H 300..6000, else ignored; x/y unchecked | indirect (window frame) | whitelist; `_save` only when changed on close |
| `check_updates` | bool | `True` | `core.py:711` `auto_check_update`; `core.py:331` | load `bool(v)`; auto check at most once per run; requires accepted terms | yes (About page) | whitelist-persisted |
| `custom_res` | str | `""` | `core.py:276`; `core.py:341,343,351` | any non-empty string is true; `res` custom→`1`, list→`""`; w/h→`1` | indirect (resolution choice) | whitelist-persisted |
| `check_prerelease` | bool | `False` | `core.py:723-726`; `update.py:161` | load `bool(v)`; passed to `update.check(prerelease=)` | yes (About page) | whitelist-persisted |
| `language` | str | `"auto"` | `core.py:79`; `i18n.py:37-48`; `privacy.py` | `resolve` strips and lowercases; zh/en direct, anything else follows system; form/apply do not trim | no (manual edit; legacy Tk had one) | whitelist-persisted |
| `privacy_accepted` | str | `""` | `privacy.py:22,48-56`; `core.py:995-1005`; `core.py:711-716` | compared as string with `VERSION="1"`; different means pending; `accept` writes `"1"` | indirect (accept terms) | whitelist-persisted |
| `tray_on_close` | bool | `True` | `core.py:426` derived from close_action; legacy `app.py:4488` | WebUI does not read it directly; apply overwrites cfg tray_on_close | no (legacy compatibility key) | whitelist-persisted |
| `autostart` | bool | `False` | `core.py:1073`; `autostart.py:130-160` | load `bool(v)`; turning off also turns off auto_stream; triggers `_sync_autostart` | yes (Boot page) | whitelist-persisted |
| `update_dir` | str | `""` | `update.py:503-526`; `core.py:809,830` | strip + `expandvars` + `expanduser`; empty or unwritable falls back to `data_dir()/updates`; setting value not rewritten | no (manual edit; legacy Tk had one) | whitelist-persisted |
| `delete_installer` | bool | `True` | legacy `app.py:4054,4301`; `update.py:403,438`; `core.py:829` not passed | load `bool(v)`; WebUI always passes True and does not read this key | no (WebUI gap) | whitelist-persisted |
| `animations` | bool | `True` | `anim.py:27,63-67`; legacy `app.py` | load `bool(v)`; no WebUI consumer (tests freeze no `import anim`) | no (manual edit; no effect in WebUI) | whitelist-persisted |
| `vdd_off_mode` | str | `"deep"` | `session.py:231-246,293-323`; `core.py:428,1277`; `core.py:291-293` | UI only deep/desk, unknown displays as desk; cfg keeps raw value; `_vdd_off_mode` lowercases without strip | yes (Boot page) | whitelist-persisted |
| `close_action` | str | `"ask"` | `bridge.py:367-376`; `core.py:426,1075` | ask/tray/quit; bridge treats anything else as ask; apply derives tray_on_close from it | yes (Boot page) | whitelist-persisted |
| `auto_stream` | bool | `False` | `core.py:1017`; `main.py:409-410,665-666`; `autostart.py` | load `bool(v)`; turning off autostart also forces False; drives `--minimized`/`--stream` | yes (Boot page) | whitelist-persisted |
| `auto_stream_wait` | int | `60` | `core.py:1024,1030-1055` | load only `int(v)`; ≤0 waits forever; form/apply `or 0`; UI choices in `app.js` | yes (Boot page) | whitelist-persisted |
| `notify` | bool | `True` | `core.py:767,1058,298,372` | load `bool(v)`; master switch | yes (Notifications page) | whitelist-persisted |
| `notify_stream` | bool | `True` | `core.py:300`; legacy `app.py` NOTIFY_KINDS | load `bool(v)`; form fallback False (inconsistent with default; §8) | yes (Notifications page) | whitelist-persisted |
| `notify_manual` | bool | `False` | `core.py:300`; legacy `app.py` NOTIFY_KINDS | load `bool(v)`; form fallback False | yes (Notifications page) | whitelist-persisted |
| `notify_fail` | bool | `True` | `core.py:1060`; `core.py:300` | load `bool(v)`; form fallback True | yes (Notifications page) | whitelist-persisted |
| `notify_driver` | bool | `True` | `core.py:300`; legacy `app.py:3494-3506` | load `bool(v)`; WebUI only exposes the form field, no direct consumer | yes (Notifications page) | whitelist-persisted |
| `notify_update` | bool | `True` | `core.py:769`; `core.py:300` | load `bool(v)`; form fallback True | yes (Notifications page) | whitelist-persisted |
| `notify_apk` | bool | `True` | `core.py:300`; legacy `app.py:3494-3506` | load `bool(v)`; WebUI only exposes the form field, no direct consumer | yes (Notifications page) | whitelist-persisted |
| `notify_misc` | bool | `True` | `core.py:300`; legacy `app.py:3494-3506` | load `bool(v)`; form fallback False (inconsistent; §8) | yes (Notifications page) | whitelist-persisted |
| `pointer_default` | bool | `False` | `settings.py:186-188`; not read by `core.py` | migration marker: false on load forces `draw_mouse=True` and sets True; made durable by save | no (internal marker) | whitelist-persisted |
| `update_offered` | str | `""` | `core.py:757-763`; `core.py:760` | value is latest + language tag (`（测试版）` / ` (beta)`); written only by auto check while not streaming | no (internal marker) | whitelist-persisted |

### 1.4 Counts, Declaration Order, and Canonical Output

- Declaration order: `KEYS` is width..touch; `EXTRA` is window..update_offered (`host/settings.py:48-115`); the on-disk order is independent of declaration order and is alphabetical by key via `sort_keys=True`.
- Type counts: bool 21 (KEYS 5 + EXTRA 16), int 9 (KEYS 8 + EXTRA 1), str 14 (KEYS 6 + EXTRA 8).
- `save()` additionally accepts float and None (see §2.3), so the "44-key types" are the default and load contract, not a save input restriction.
- Fixture selection: all 44 keys; `pointer_default=true`, `draw_mouse=false`, `vdd_off_mode=desk`, `close_action=tray`, `position=custom`, `pos_x=-120`, `pos_y=45`, `auto_stream=true`, `auto_stream_wait=90`, `update_offered=2.4.8+2.4.8`, `window=1000x700+80+60`; at least 30 non-default values (test 221-222).

## 2. Special Semantics (Frozen load / save Behavior)

### 2.1 load Algorithm

1. Defaults: `out = {k: DEFAULTS[k] for k in KEYS if k in DEFAULTS}`, then `out.update(_EXTRA_DEFAULTS)` (`settings.py:153-154`); no directory or file is created.
2. Read: `open(path(), "r", encoding="utf-8-sig")` followed by `json.load` (`settings.py:161-162`).
3. `FileNotFoundError` returns defaults; any other exception (bad JSON, encoding error, permission) also returns defaults (`settings.py:163-166`), with no log.
4. A non-dict top level (list, string, number, null, bool) returns defaults (`settings.py:167-168`).
5. Whitelist: only `k in KEYS or k in EXTRA` enters the overlay loop; everything else is silently skipped (`settings.py:169-171`).
6. Type conversion: bool→`bool(v)`; int→`int(v)`, and `continue` keeps the default on `TypeError/ValueError`; str→`str(v)`; anything else verbatim (`settings.py:172-183`). No range, enum, or length validation.
7. `pointer_default` migration: runs only after the file parses as a dict; when `not out.get("pointer_default")`, forces `draw_mouse=True` and `pointer_default=True` (`settings.py:186-188`).
8. Returns `out` (44 keys); writes nothing and leaves the original file untouched.

### 2.2 Type Conversion Defects (Frozen)

| Target type | Implementation | Input examples | Result | Tests |
| --- | --- | --- | --- | --- |
| bool | `bool(v)` | `"false"` / `"0"` / `"no"` / `" "` / `1` / `0` / `None` | every non-empty string is True; `0`, `""`, `None` are False | `test_bool_int_str_coercion_defects`, `test_bool_fields_take_python_truthiness` |
| int | `int(v)`, keep default on failure | `"1280"`, `90.0`, `-5`, `True`, `"abc"`, `[]`, `None`, `""` | 1280, 90, -5, 1; failed cases keep the default | same as above |
| str | `str(v)` | `None`, `True`, `123` | `"None"`, `"True"`, `"123"` | same as above |
| Unknown keys | whitelist | `theme`, `auto_extra`, `spatial_aq`, `gop`, `monitor`, `auto_launch`, `future_key` | load ignores; save does not write | `test_unknown_and_unsupported_keys_are_dropped` |

### 2.3 Whitelist, Unknown Keys, and Scalar Filtering

- load skips unknown keys; save iterates only `KEYS + EXTRA` (`settings.py:195-199`) and keeps only `bool/int/float/str/None` scalars.
- Non-scalar values drop the whole key: `width: [1]` and `encoder: {"x": 1}` are not written; `touch: None` is kept as `null` (test 250-282).
- After save and reload: `null` becomes False via `bool(None)`; lists/dicts fall back to defaults; `float` can be written (`_TYPES` has no float) and is converted to the target type on load.
- Although `theme` and `auto_extra` enter `Core.settings` at runtime, they are not on the whitelist and are silently dropped by `_save()`.

### 2.4 utf-8-sig and BOM

- Read: `utf-8-sig`, so files with or without a BOM both load; this fixes the old `json.load` failure on Notepad-saved BOM files that silently discarded all settings (`settings.py:156-162`; `test_bom_and_chinese_roundtrip`).
- Write: `encoding="utf-8"` without BOM; `ensure_ascii=False` keeps Chinese as raw text (no `\uXXXX`); the fixture and tests assert no BOM on disk.
- The `migrate_old_data_dir` pointer is read as `utf-8-sig`; `update.run_installer` writes `apply_update.ps1` as `utf-8-sig` + CRLF (`update.py:460-463`), unlike settings.json.

### 2.5 Corrupt Files / Non-dict Fall Back to Defaults

- Corrupt corpus (`test_bad_files_fall_back_to_defaults`): `""`, `"{bad"`, `"[]"`, `"\"just a string\""`, `"null"`, `"123"`, `'{"width": 1280'`, `'{"width": 1280,}'`.
- All return `EXPECTED_DEFAULTS` and leave the original bytes unchanged; `pointer_default=False`, `draw_mouse=True` (migration not triggered).
- Risk: the next save overwrites the corrupt file with defaults or the current in-memory state; there is no `.bak`, no corruption log, and no user prompt.

### 2.6 pointer_default One-Time Migration

- Meaning: before 2.0.0, `draw_mouse=false` was not a user decision (native capture could not draw the pointer); the first 2.4.9 load of an old file forces the pointer on and records the marker.
- Matrix (`test_pointer_default_migration_semantics`): `{draw_mouse:false, width:1280}` → `draw_mouse=true, pointer_default=true, width=1280`; `{draw_mouse:false, pointer_default:false}` → forced `true/true`; `{draw_mouse:false, pointer_default:true}` → keeps `draw_mouse=false`; `{}` → `true/true`.
- Missing or corrupt file: returns defaults early with `pointer_default=false`, `draw_mouse=true`, no migration.
- Migration is in memory only; it becomes durable after an explicit save and then persists across loads.
- First-run defect (`test_first_run_explicit_draw_mouse_false_is_lost`): the first `load()` yields `pointer_default=false`; the user sets `draw_mouse=false` and saves; the next `load()` flips it back to true because the marker is still false, losing the explicit false. Keeping false requires also writing `pointer_default=true` (not exposed in the UI).

### 2.7 Atomic save and Serialization

- After filtering: `json.dump(payload, f, ensure_ascii=False, indent=2, sort_keys=True)` (`settings.py:205-206`).
- Target directory: `os.makedirs(d, exist_ok=True)`; temp file: `tempfile.mkstemp(dir=d, prefix=".settings-", suffix=".tmp")` in the same directory so `os.replace` is atomic.
- `flush()` + `os.fsync(f.fileno())`, then `os.replace(tmp, target)`; on exception the temp file is removed and `None` is returned; success returns the target path (`settings.py:204-217`).
- Output details: UTF-8 without BOM, LF, 2-space indent, keys alphabetically, raw Chinese, no trailing newline (`test_full_fixture_roundtrip_is_lossless` asserts `not text.endswith("\n")`; the fixture itself has one trailing newline for canonical comparison).
- Failure test: when the target path is occupied by a directory, `save()` returns `None`, the directory remains, and no temp file is left (`test_save_failure_returns_none_and_cleans_temp`).
- Temp files are cleaned only on the exception path; a crash or power loss can leave `.settings-*.tmp` behind (untested).

### 2.8 Old-Location Settings Migration (migrate_legacy)

- `LEGACY_DIR = ~/.droidextend`, `LEGACY_FILE = .../settings.json` (`settings.py:22-23`).
- If the target exists or the legacy file does not exist → `None`; it never overwrites (`test_migrate_legacy`).
- Otherwise `os.makedirs` + `shutil.copy2` and return the target path; an optional `log` callback records "已把旧设置从 … 搬到 …"; exceptions are swallowed and return `None`.
- It only copies `settings.json`, not logs; the legacy file is kept; the subsequent `load()` triggers `pointer_default` migration (old `draw_mouse=false` becomes true).
- The current entry point never calls it (see §5.3).

## 3. Keys That Stay in Memory at Runtime

The following keys are not in `KEYS`/`EXTRA`, so `st.save()` never writes them; some of them live in `Core.settings` in memory.

| Key | Runtime source | Default | Persisted | Behavior and tests |
| --- | --- | --- | --- | --- |
| `theme` | `Core._set_field("theme")` / `Core.form()` (`core.py:328,362-366`); read by `main.py:607`, `bridge.py:69` | form shows `"auto"`; rendering defaults to `"dark"` | no | setting light is memory-only and repaints the native frame immediately; form returns to auto after restart (`test_theme_is_accepted_in_memory_but_not_persisted`) |
| `auto_extra` | `Core._sync_autostart()` (`core.py:1082-1090`) | `""` (absent initially) | no | records the autostart command-line flags (e.g. `--minimized --stream`); a new process has no such key, so its first sync rewrites the scheduled task (`test_autostart_sync_and_auto_extra_not_persisted`) |
| `spatial_aq` | `Session.DEFAULTS` (`session.py:45`) | `True` | no | `session.cfg` only; used by `capture.py:1118` in the NVENC branch; `apply_to_cfg` does not touch it |
| `gop` | `Session.DEFAULTS` (`session.py:46`) | `0` | no | `session.cfg` only; `capture.py:1019-1021`: 0 means auto/infinite GOP; `apply_to_cfg` does not touch it |
| `monitor` | `Session.DEFAULTS` (`session.py:51`) | `""` | no | mirror target adapter name; read at `session.py:334-337`, falls back to primary/first monitor; `apply_to_cfg` does not touch it |
| `auto_launch` | `Session.DEFAULTS` (`session.py:54`) | `True` | no | `session.py:850-854` decides whether to force-stop and launch the phone app; `apply_to_cfg` does not touch it |

## 4. Session 23 Keys, apply_to_cfg, and Core._set_field

### 4.1 Session.DEFAULTS 23 Keys and Their settings Mapping

`Session.DEFAULTS` has 23 keys: 19 share name and default with `settings.KEYS`, and 4 are session-only; `tray_on_close`/`autostart`/`vdd_off_mode` are not in DEFAULTS and are added dynamically by `apply_to_cfg` (cfg has 26 keys after apply).

| Key | Default | Source | Notes |
| --- | --- | --- | --- |
| `width` | `1920` | same-named settings key (`core.py:407`) | `int` |
| `height` | `1080` | same-named settings key (`core.py:408`) | `int` |
| `hz` | `60` | same-named settings key (`core.py:409`) | `int` |
| `fps` | `60` | same-named settings key (`core.py:410`) | `int`; runtime may be lowered to panel hz |
| `bitrate_mbps` | `40` | same-named settings key (`core.py:411`) | raised to at least 4 in extend mode |
| `rate_control` | `"vbr"` | same-named settings key (`core.py:412`) | empty maps to vbr |
| `quality` | `20` | same-named settings key (`core.py:413`) | `int(v or 20)`, so 0 maps to 20 |
| `encoder` | `"h264_nvenc"` | same-named settings key (`core.py:414`) | verbatim |
| `preset` | `"p4"` | same-named settings key (`core.py:415`) | verbatim; capture side falls back again |
| `backend` | `"auto"` | same-named settings key (`core.py:416`) | empty maps to auto; otherwise verbatim |
| `draw_mouse` | `True` | same-named settings key (`core.py:420`) | `bool` |
| `spatial_aq` | `True` | session-only (`session.py:45`) | apply leaves the current `session.cfg` value untouched |
| `gop` | `0` | session-only (`session.py:46`) | apply leaves it untouched |
| `mode` | `"extend"` | same-named settings key (`core.py:423`) | verbatim |
| `position` | `"right"` | same-named settings key (`core.py:417`) | empty maps to right; otherwise verbatim |
| `pos_x` | `0` | same-named settings key (`core.py:418`) | `int(v or 0)` |
| `pos_y` | `0` | same-named settings key (`core.py:419`) | `int(v or 0)` |
| `monitor` | `""` | session-only (`session.py:51`) | apply leaves it untouched; mirror target name |
| `install_apk` | `True` | same-named settings key (`core.py:424`) | always writes True, ignoring the settings value |
| `reinstall_apk` | `False` | same-named settings key (`core.py:425`) | `bool` |
| `auto_launch` | `True` | session-only (`session.py:54`) | apply leaves it untouched |
| `touch` | `True` | same-named settings key (`core.py:421`) | `bool` |
| `match_phone` | `True` | same-named settings key (`core.py:422`) | `bool` |

### 4.2 apply_to_cfg Behavior

- Call sites: `Core.start()` (`core.py:1318`) and `bridge act("save_settings")` (`bridge.py:94-97`); overlays settings onto `session.cfg` (`core.py:403-431`).
- All 19 KEYS are overwritten key by key; `install_apk` is always written True and is never read anywhere in the repo (the settings value is ignored; test c2: settings False still yields True); `reinstall_apk`/`draw_mouse`/`touch`/`match_phone` use `bool`.
- Three derived keys: `tray_on_close = (close_action != "quit")`; `autostart = bool(autostart)`; `vdd_off_mode = str(vdd_off_mode or "deep")` (verbatim, no trimming or lowercasing).
- When `mode == "extend"`, `bitrate_mbps = max(bitrate_mbps, 4)` (`core.py:429-430`); mirror does not raise it.
- Not copied: `auto_stream`, `auto_stream_wait`, `notify*`, `language`, `theme`, `window`, `check_*`, `update_*`, `privacy_accepted`, `delete_installer`, `animations`, `pointer_default`, `custom_res`; `auto_stream` never enters cfg (test 798, 825).
- The 4 session-only keys keep their existing `session.cfg` values (the fixture test injects them before apply and asserts they are unchanged).
- In-memory edits do not enter cfg immediately: after `_set_field("mode", "mirror")`, `session.cfg["mode"]` remains `extend` until the next `apply_to_cfg`/`start` (test 830-838).
- `_sync_autostart()` is always called at the end (`core.py:431`).

### 4.3 Core._set_field Normalization and Side Effects

| Field (page name) | Target key(s) | Conversion / normalization | Failure / bounds | Side effects |
| --- | --- | --- | --- | --- |
| `res` | `width`, `height`, `custom_res` | custom label→`custom_res="1"`; otherwise `custom_res=""` and parse `WxH` as ints | parse failure→False; no 160..16384 clamp (`100x100` passes); `custom_res` may be cleared before a failed parse without saving | `_save()` on success |
| `w` / `h` | `width` / `height`, plus `custom_res="1"` | `int(value)` | 160..16384; 159/16385/non-number→False, 160/16384 pass | `_save()` |
| `hz`, `fps`, `bitrate`, `quality`, `posX`, `posY`, `autoStreamWait` | `hz`, `fps`, `bitrate_mbps`, `quality`, `pos_x`, `pos_y`, `auto_stream_wait` | `int(value)`; see target mapping | any integer (0, negative, 100000) accepted; non-number/empty→False | `_save()` |
| `encoder` | `encoder` | `str(value)`; resets preset if it is not in the new encoder preset table | almost never fails | `_save()` |
| `rc`, `preset`, `backend`, `position`, `mode`, `theme`, `language`, `closeAction`, `vddOffMode` | `rate_control`, `preset`, `backend`, `position`, `mode`, `theme`, `language`, `close_action`, `vdd_off_mode` | `str(value)` verbatim; no enum, trimming, or lowercasing | any string is accepted and persisted (except theme) | `_save()`; closeAction also triggers `_sync_autostart`; theme also triggers `bridge.theme_frame` |
| `notify` | `notify` and `notify_<kind>` | dict: write `notify=bool(master)` if present and `bool` for each present kind; non-dict: `notify=bool(value)` | unknown kinds ignored; `"false"`→True | `_save()` |
| `drawMouse`, `touch`, `matchPhone`, `reinstallApk`, `autoStream`, `autostart`, `checkUpdates`, `checkPrerelease` | `draw_mouse`, `touch`, `match_phone`, `reinstall_apk`, `auto_stream`, `autostart`, `check_updates`, `check_prerelease` | `bool(value)` truthiness | `"false"`/`"0"`→True; `0`/`""`/`None`→False | `_save()`; autostart/autoStream trigger `_sync_autostart`; autostart=False with auto_stream=True forces `auto_stream=False` and logs |
| Unknown field | — | — | returns False, writes nothing | none |

- The success path always calls `_save()`; `_save` catches exceptions and logs "保存设置失败" but does not check the `None` return of `st.save()` (see §8).
- `_set_field` accepts only the 29 page fields above (including `notify`); `window`, `update_dir`, `privacy_accepted`, `update_offered`, `pointer_default`, `delete_installer`, `animations`, and similar keys can only be written by internal paths or manual file edits.
- Exact link log: `取消了开机自动启动，「开机后自动开始投屏」也一并取消。` (`core.py:391`).

### 4.4 _sync_autostart and Boot Linkage

- Triggers: `_set_field` for `autostart`/`autoStream`/`closeAction` (`core.py:393-394`) and the end of every `apply_to_cfg()` (`core.py:431`).
- Rules (`core.py:1073-1091`): when `autostart=False` and `auto.enabled()`, call `auto.remove()`, set `auto_extra=""`, `_save()`, and log "已取消开机自动启动。"; otherwise do nothing.
- When `autostart=True`: `close_action=="tray"` or `auto_stream` appends `--minimized`; `auto_stream` appends `--stream`; `key=" ".join(extra)`. Only when `auto_extra != key` or `not auto.enabled()` does it call `auto.write(extra)`, then set `auto_extra=key`, `_save()`, and log "已设置开机自动启动：…".
- Because `auto_extra` is not persisted, the first sync in every new process (`apply_to_cfg` or a user toggle) rewrites the scheduled task; within one process, a matching target command with `auto.enabled()` true does not rewrite (test c4).
- Exceptions are caught and logged as "设置开机自启动失败：…" without propagating (test c5); `autostart.write` prefers the scheduled task (`/SC ONLOGON /RL HIGHEST`) and falls back to the HKCU Run key (`autostart.py:80-142`).
- Turning off autostart also clears auto_stream only inside `_set_field` (`core.py:389-391`); `apply_to_cfg` does not clean up in reverse. With a hand-edited `autostart=false, auto_stream=true`, only the task is removed while `auto_stream` stays in settings.

### 4.5 Core.form Read-Path Normalization

- `rc` only vbr/cbr, invalid→vbr; `backend` ddagrab/gdigrab and invalid→auto; `position` only right/left/custom, above/below/invalid→right; `mode` verbatim.
- `vdd_off_mode`: empty/None→deep; only deep/desk kept; every other non-empty string (including `desktop`, ` deep `, `DEEP`)→desk; `close_action` only `or "ask"`, no validation; `language` verbatim without trimming (`" fr "` stays).
- `encoder` not in `_enc_items` → prefers `h264_nvenc`, else first item; `preset` not in the matching preset table → `veryfast` (x264) or `p4` (others).
- `notify` fallbacks: master=True; fail/driver/update/apk=True; stream/manual/misc=False. This disagrees with `_EXTRA_DEFAULTS` where stream=True and misc=True; it only surfaces when settings lack those keys (see §8).
- Numbers: `hz/fps/bitrate/quality` use `int(s.get(k, default))` (no `or`; None would raise, but `load()` guarantees int keys); `pos_x/pos_y` use `or 0`; `auto_stream_wait` uses `or 0` (None→0, unlike default 60).
- `custom = bool(custom_res) or res not in _res_list`; `resList` appends the custom label at the end; `window` is not in form.

## 5. Data Directory and Migration Chain

### 5.1 paths.data_dir Resolution Order

1. `ROOT`: when frozen (PyInstaller) it is `dirname(sys.executable)`; from source it is the parent of `host/` (the repo root) (`paths.py:8-14`).
2. Process cache `_DATA_DIR`: if not None and `refresh=False`, return immediately (`paths.py:35,59-60`); changing `DROIDEXTEND_HOME` at runtime has no effect without `data_dir(refresh=True)` or a restart.
3. `%DROIDEXTEND_HOME%`: wins only when the directory exists and is writable (`_usable`: isdir + write `.de-write-test` then remove), returning `abspath` (`paths.py:38-53,61-64`); a missing directory is not created and falls back to `ROOT`.
4. Otherwise `ROOT` (`paths.py:65-66`).
5. `set_data_dir(path)` creates the directory and only changes memory (`paths.py:79-89`); `forget_data_dir()` clears the cache (`paths.py:92-96`). Tests point at a temp directory via `paths.set_data_dir` and restore `_DATA_DIR` in cleanup (test 111-123).
6. `st.path()` joins `paths.data_dir()` with `settings.json` on every call (`settings.py:26-28`); `st.where()` returns the same path (`settings.py:220-221`).

### 5.2 Legacy Layout and Migration Functions

| Legacy location | Entry point | Target / rules | Tests |
| --- | --- | --- | --- |
| `~/.droidextend/settings.json` | `settings.migrate_legacy` (`settings.py:31-43`) | `copy2` to `data_dir()/settings.json` only when the target is absent; no overwrite, legacy file kept; exceptions return None; the subsequent `load()` triggers pointer migration | `test_migrate_legacy` |
| `%LOCALAPPDATA%/DroidExtend/data_dir.txt` (`~` when LOCALAPPDATA is absent) | `paths.migrate_old_data_dir` (`paths.py:99-140`) | pointer read as utf-8-sig and stripped; target is current `data_dir()`; same source/target under normcase skips copying; copies only `settings.json`, `DroidExtend.log`, `vdd_off.log`, `vdd_install.log` when source exists and target does not, via `copy2`; after a successful pointer read `finally` removes the pointer; other files untouched | `test_migrate_old_data_dir` |
| Old `%TEMP%` leftovers | `paths.clean_old_temp` (`paths.py:143-169`) | removes the `droidextend_update` directory and `droidextend_vdd_elevate.ps1`, `droidextend_vdd_restart.ps1`, `droidextend_vdd_toggle.ps1`; returns the removed count | no direct unit test (`test_animations...` asserts webui has no call) |
| Update directory | `update.update_dir` (`update.py:503-526`) | strip + `expandvars` + `expanduser`; non-empty and writable (`_writable_dir` calls `makedirs`) is used; otherwise `data_dir()/updates`; empty/spaces/bad path fall back | `test_update_dir_contract` |

### 5.3 Broken Chain at the Current Entry Point

- `migrate_old_data_dir`, `clean_old_temp`, and `migrate_legacy` are called repo-wide only from `host/app.py:4810-4814`; `host/app.py` is the pre-2.4.2 Tk interface and has no entry point that starts it (`AGENTS.md:43-44`).
- The new entry point `host/webui/main.py` never calls any of the three; `test_animations_contract_and_webui_has_no_consumer` scans `host/webui/**/*.py` and asserts the absence of `migrate_legacy`, `migrate_old_data_dir`, `clean_old_temp`, and `import anim`, while asserting legacy `app.py` contains `import anim` and `migrate_old_data_dir`.
- Consequence: users upgrading from ≤1.6.5 to 2.4.9 do not get `~/.droidextend/settings.json` migrated, data under the old `data_dir.txt` moved back, or old TEMP leftovers cleaned; `data_dir.txt` stays under `%LOCALAPPDATA%`.
- The installer still lists `{app}/data_dir.txt` and `{localappdata}/DroidExtend/data_dir.txt` for deletion on uninstall (`tools/installer/DroidExtend.iss:223,228-229`); this must be reconciled with the code state where the pointer has been removed during the Rust migration.

## 6. Legacy 2.4.9 Compatibility and Rust Schema v1 Migration Recommendations

### 6.1 Compatibility Surface to Preserve or Explicitly Decide

- 44 key names, types, defaults, and semantics; the fixture is the golden sample; reads accept UTF-8 with or without BOM and missing keys take defaults; writes are canonical (indent 2, sort_keys, ensure_ascii=false, no BOM, LF, no trailing newline).
- `pointer_default` migration semantics and no migration for missing/corrupt files; whether to keep or fix the first-run loss of an explicit `draw_mouse=false` needs confirmation.
- Normalization differences across `Core.form`/`_set_field`/`apply_to_cfg` and `Session` (backend `ddagrab`, position `above/below`, vdd_off_mode `desktop`/whitespace, `install_apk` always True, `tray_on_close` derived).
- Runtime behavior of `theme`, `auto_extra`, and the 4 session-only keys; if Rust changes persistence it needs a versioned migration and defined UI behavior.
- Whether the legacy layout migration chain is restored or explicitly dropped; the `update_offered` string format and language tag; the `window` geometry string format.

### 6.2 Schema v1 Recommendations (Aligned with ADR-005)

1. Version: write `schema_version` (integer 1); absence means a 2.4.9 legacy file; a version higher than current reads known keys, preserves unknown keys, warns, and does not overwrite. Legacy Python drops `schema_version` on save because of its whitelist, so downgrading loses the version marker; note this in documentation and backups.
2. Preserve unknown keys: `#[serde(flatten)] extra: BTreeMap<String, Value>`; never drop on read, write back on save; `schema_version` chooses migration paths only and is not grounds for deletion. Note that after Rust writes unknown keys back, a later legacy Python save still drops them; this is a one-way downgrade risk and must be documented.
3. Backup: before saving, write the previous valid file to `settings.json.bak` (backup before replace); on a corrupt main file first quarantine it as `settings.json.corrupt-<timestamp>`, then try `.bak` or fall back to defaults; keep the original file, log, and surface a UI notice instead of overwriting silently; if `.bak` is also corrupt, provide recovery instructions.
4. Default retention: missing keys take defaults; explicit `null` should be treated as "invalid → default + warning" rather than `str(None)="None"`; load always yields the full 44-key model; bad values or unknown keys must not delete other keys; failed migration keeps the old file.
5. Strict types and ranges: bool accepts only JSON true/false (whether 0/1 is compatible needs a decision), no longer treating `"false"` as true; int accepts JSON integers and a documented numeric-string migration, rejecting bool, float, NaN, Infinity, and values outside i64; enums and ranges as defined in §4/§8; invalid values fall back to defaults or enter a correction queue with a notice, never straight into the runtime layer.
6. Migration rules: a legacy bool-string/number mapping table; `pointer_default` migrated only for "legacy file without marker" or kept as a marker (the first-run explicit-false fix needs confirmation); whether `install_apk`, `delete_installer`, `tray_on_close`, `theme`, and `auto_extra` regain persistence or effect needs confirmation.
7. Atomic writes and concurrency: same-directory temp file + flush + fsync + rename; fsync the backup before replace; single-instance (`main.py:556`) only prevents multiple processes, so add a library-level lock or mtime check before write; define cleanup for crashed `.tmp` leftovers.
8. Output format: UTF-8 without BOM, LF, 2-space indent, sorted keys, raw Chinese; the trailing newline needs a decision — current `save()` emits no trailing newline while the fixture has one; reading both and writing without a trailing newline is recommended for byte compatibility.
9. Legacy data migration: restore `~/.droidextend`, `data_dir.txt`, and old TEMP cleanup; back up before copying, never overwrite an existing target, keep old files on failure, and report via startup log and settings notice; remove the pointer only after copying/confirmation succeeds, otherwise retain it for retry.

### 6.3 Fuzz / Roundtrip Test Vectors

| ID | Input / scenario | Current 2.4.9 expectation | Rust v1 expectation / notes |
| --- | --- | --- | --- |
| V01 | Canonical full 44-key fixture | load equals fixture; save is canonical without trailing newline or BOM; reload unchanged | byte-identical recommended (or explicit newline policy) |
| V02 | Missing file | defaults; no directory/file created | same |
| V03 | BOM + Chinese (`update_dir`, `update_offered`) | BOM readable; write has no BOM and no escaping; reload matches | same |
| V04 | Eight corrupt corpus inputs (empty, truncated, trailing comma, array, string, null, number) | all return defaults; original bytes unchanged | quarantine corrupt file/backup first, then `.bak` or defaults with notice |
| V05 | Non-dict top level | defaults | same |
| V06 | Unknown keys, `theme`, `auto_extra`, session-only, `future_key` | load ignores; save drops | unknown keys preserved and written back (intentional change); theme/auto_extra pending decision |
| V07 | Bool strings/numbers (`"false"`, `"0"`, `"no"`, `""`, `0`, `None`) | truthiness: non-empty string→True | strict parsing (intentional change) + migration table |
| V08 | Loose int inputs (`"1280"`, `90.0`, `-5`, `True`, `"abc"`, `[]`, `None`, `""`) | 1280, 90, -5, 1, default | accept only integers and documented migrations |
| V09 | Loose str inputs (`None`, `True`, `123`) | `"None"`, `"True"`, `"123"` | reject or fall back to default |
| V10 | Out-of-range/bogus enums (width 99999, height 1, fps 0, hz -1, bitrate -10, quality 999, wait -1, bogus enums) | load passes through verbatim; no validation | validate and report/default/clamp; never feed directly into runtime |
| V11 | pointer_default four-case matrix + missing/corrupt + save/reload | see §2.6 | reproduce or make an explicit migration decision |
| V12 | First-run explicit `draw_mouse=false`, save, reload | flipped back to true | fix to keep false (pending confirmation) |
| V13 | w/h bounds 159/160/16384/16385; `res=100x100`; `res="abc"` | 160..16384 pass; res bypasses; abc fails | unified validator and confirmed res clamp policy |
| V14 | Autostart link: on/off, close_action=tray, auto_stream, write failure | task write/remove, `auto_extra` not persisted, off-linkage, error log | preserve behavior; `--minimized`/`--stream` compatible |
| V15 | New process with missing `auto_extra`, matching target | first sync rewrites task; same-process match skips | decide whether to persist `auto_extra` |
| V16 | Legacy migration: legacy file, data_dir.txt, same-dir pointer, existing target, corrupt pointer | copy once/no overwrite/target wins/pointer removed; failure retained | add backups, retain old files on failure, log and notify |
| V17 | update_offered: auto check/manual/streaming/pre-release zh/en | auto non-streaming writes `latest+tag`; manual and streaming skip; tag follows language | language-independent key recommended; confirm `"2.4.8+2.4.8"` legacy value handling |
| V18 | JSON edges: CRLF, duplicate keys, NaN/Infinity, `10^100`, lone surrogate, BOM + empty file | CRLF readable; duplicate last-wins; Python accepts NaN; big int readable; failed write returns None | define an oracle for Python differences; fuzz must not panic |

## 7. Frozen Test Vectors

### 7.1 Files and How to Run

- Fixture: `tests/fixtures/settings-2.4.9.json`, 1014 bytes, 46 JSON lines + one trailing newline, SHA-256 `e5aef4d74dc29ec009255f483182a7392626b8fa965d7493d35ffc97fe8a05ce`; canonical is `ensure_ascii=False, indent=2, sort_keys=True` + `\n`; all 44 keys; at least 30 non-default values.
- Tests: `tests/test_settings_freeze.py`, 1324 lines, 35 cases; run from the repo root with `python -B -m unittest tests.test_settings_freeze` (2026-12-15 baseline: `Ran 35 tests in 0.381s`, `OK`).
- Isolation: `_TempDataDir` uses `paths.set_data_dir(tempdir)` and restores `_DATA_DIR`; writes only to temp directories; autostart/notify/update/vdd/repair are faked; the real registry and data folder are untouched; do not import `host/webui/main.py` directly (`main.py:88` redirects stdout/stderr into `logs/boot.log`).

### 7.2 List of 35 Cases

| # | Class.test | Frozen assertion |
| --- | --- | --- |
| 1 | `SettingsSchemaTest.test_key_counts_order_and_uniqueness` | KEYS 19, EXTRA 25, 44 unique; matches module constants; disjoint sets |
| 2 | `SettingsSchemaTest.test_defaults_match_frozen_table` | `st.load()==EXPECTED_DEFAULTS`; exact types; missing file creates nothing |
| 3 | `SettingsSchemaTest.test_session_defaults_and_session_only_keys` | `DEFAULTS` 23; 19 KEYS values match; 4 session-only not in settings; `Session.cfg==DEFAULTS` |
| 4 | `SettingsSchemaTest.test_fixture_is_canonical_full_snapshot` | no BOM, single trailing newline, canonical; 44 key types; selected values; >=30 non-default |
| 5 | `LoadSaveTest.test_missing_file_returns_defaults_without_writing` | defaults; `where()==path()`; no file/dir created |
| 6 | `LoadSaveTest.test_full_fixture_roundtrip_is_lossless` | load==fixture; save canonical without trailing newline or BOM; only settings.json; reload matches |
| 7 | `LoadSaveTest.test_unknown_and_unsupported_keys_are_dropped` | unknown/theme/auto_extra/session-only dropped on write and read; list/dict keys dropped whole; `touch:null` kept; `draw_mouse` kept |
| 8 | `LoadSaveTest.test_save_is_atomic_and_cleans_temp` | only settings.json; readable content; no temp leftovers |
| 9 | `LoadSaveTest.test_save_failure_returns_none_and_cleans_temp` | returns None when target is a directory; no temp leftovers |
| 10 | `LoadSaveTest.test_bom_and_chinese_roundtrip` | BOM readable; raw Chinese roundtrip; no BOM or `\u` escapes on write |
| 11 | `LoadSaveTest.test_bad_files_fall_back_to_defaults` | 8 corrupt inputs return defaults; file unchanged; no migration |
| 12 | `LoadSaveTest.test_bool_int_str_coercion_defects` | matrix of bool truthiness, loose int, str(None), etc. |
| 13 | `LoadSaveTest.test_out_of_range_values_are_not_validated_on_load` | out-of-range values and bogus enums enter memory verbatim |
| 14 | `LoadSaveTest.test_pointer_default_migration_semantics` | four-case matrix, missing/corrupt files, save makes it durable |
| 15 | `LoadSaveTest.test_first_run_explicit_draw_mouse_false_is_lost` | explicit false saved on first run is flipped back to true on next load |
| 16 | `LoadSaveTest.test_migrate_legacy` | copy once, no overwrite, None without legacy file, load migrates afterwards |
| 17 | `LoadSaveTest.test_migrate_old_data_dir` | 4 files moved, target wins, other files ignored, pointer removed, same-dir skips copy but removes pointer |
| 18 | `CoreConfigTest.test_theme_is_accepted_in_memory_but_not_persisted` | light in memory, not persisted, form auto after restart; source assertions for theme reads and JS |
| 19 | `CoreConfigTest.test_bool_fields_take_python_truthiness` | strings false/0→True; number 0→False; notify dict; autoStream empty/string |
| 20 | `CoreConfigTest.test_numeric_fields_clamp_and_coercion` | w/h 160..16384; res bypasses; other ints any value; unknown field False without writing |
| 21 | `CoreConfigTest.test_autostart_sync_and_auto_extra_not_persisted` | task write/remove, auto_extra not persisted, new-process rewrite, closeAction, error log |
| 22 | `CoreConfigTest.test_apply_to_cfg_mapping_and_session_only_keys` | 19 KEYS + 3 derived mappings, auto_stream absent from cfg, 4 session-only preserved, install_apk always True, bitrate raise, deferred apply |
| 23 | `CoreConfigTest.test_form_defaults_and_normalization` | empty settings defaults, invalid enum fallbacks, notify fallbacks, custom_res, encoder/preset fallbacks |
| 24 | `CoreConfigTest.test_update_offered_and_notification_gating` | auto check writes update_offered; streaming/manual skip; notification gating; pre-release tag; auto_check_update gating and once-only |
| 25 | `CoreConfigTest.test_reset_settings_rewrites_defaults_without_autostart_sync` | deletes file and rewrites 44 defaults; no autostart sync; one refresh_env; reload triggers pointer migration |
| 26 | `CoreConfigTest.test_prepare_power_off_always_disables_node` | `disable_node=True, fast=True` before shutdown; success deletes marker; failure keeps marker and logs |
| 27 | `SessionVddConfigTest.test_vdd_off_mode_normalization` | None/empty/deep/DEEP→deep; desktop/desk verbatim; whitespace not trimmed |
| 28 | `SessionVddConfigTest.test_shut_vdd_down_only_for_effective_deep` | disables only when lower()==deep and device enabled; skip_vdd_off skips |
| 29 | `SessionVddConfigTest.test_core_shutdown_raw_vdd_mode_case_mismatch` | Core.shutdown disables only for raw deep; DEEP/desk/desktop/whitespace skip; `_did_stream=False` does not touch vdd |
| 30 | `ConsumersTest.test_privacy_acceptance_roundtrip` | VERSION="1"; needs_accept rules; accept writes "1"; save/load roundtrip |
| 31 | `ConsumersTest.test_i18n_resolve_contract` | auto/empty/None follow system; zh/en/case/whitespace; invalid follows system; set_lang |
| 32 | `ConsumersTest.test_update_dir_contract` | empty/spaces fall back to `data_dir()/updates`; custom and env expansion; bad path fallback; dir creation |
| 33 | `ConsumersTest.test_autostart_command_contract` | RUN_KEY/VALUE_NAME/TASK_NAME; pythonw/source/frozen command lines; `/SC ONLOGON`, `/RL HIGHEST` |
| 34 | `ConsumersTest.test_animations_contract_and_webui_has_no_consumer` | KEY=animations; allowed with system switch; webui has no anim/migrate calls; app.py has them |
| 35 | `ConsumersTest.test_main_geometry_via_ast_and_bridge_guards` | DESIGN 1000x640; `_geometry` valid/invalid strings and scale; bridge guards; app.js has no save_settings; main/window not imported |

## 8. Known Defects, Risks, and Open Questions

| # | Defect / risk | Evidence | Impact | Recommendation / open decision |
| --- | --- | --- | --- | --- |
| D01 | `bool(v)` truthiness defect | `settings.py:173-174`; `core.py:384`; test 331-380, 660-678 | hand-edited `"false"` or string values from UI become True | strict boolean parsing in Rust + legacy migration table; decide whether 0/1 is accepted |
| D02 | Loose int/str coercion and no range validation on load | `settings.py:175-183`; test 366-407 | `"None"` strings and out-of-range values enter runtime and may raise | strict types + range validation; invalid-value policy pending |
| D03 | First-run explicit `draw_mouse=false` is lost | `settings.py:186-188`; test 449-460 | the user cannot turn the pointer off on first run | migrate only legacy files without the marker; confirm behavior change |
| D04 | Unknown keys dropped on read and write; theme/auto_extra lost every restart | `settings.py:169-171,195-199`; test 250-282, 639-658 | upgrade/downgrade loses extension keys; theme resets; autostart task rewritten on first sync | preserve unknown keys; decide whether theme/auto_extra persist |
| D05 | Corrupt file silently resets and is overwritten by the next save; no .bak or log | `settings.py:163-166`; test 319-329 | settings silently lost with no recovery | `.bak` + corrupt quarantine + error notice (ADR-005) |
| D06 | `save()` returns None on failure and `Core._save` ignores it | `settings.py:210-216`; `core.py:397-401` | a failed write still looks successful; settings are not on disk | check the return value and report to the UI |
| D07 | `install_apk` has no consumer anywhere and `apply_to_cfg` forces True; `delete_installer` is always True in WebUI and has no UI | `core.py:424,829`; legacy `app.py:761,3321`; test 806-824 | both keys are effectively dead in the WebUI | confirm whether to keep the keys/semantics or restore UI |
| D08 | Notification defaults disagree: form fallback stream/misc=False vs `_EXTRA_DEFAULTS` True | `core.py:298-300`; `settings.py:135-142`; test 862-878 | keys missing from settings display opposite to their defaults | unify defaults, make form read `_EXTRA_DEFAULTS` |
| D09 | Four normalization paths for `vdd_off_mode` | `core.py:291-293,428`; `session.py:231-246`; `core.py:1277`; test 1055-1142 | display, cfg, and shutdown behavior diverge for `DEEP`/` desktop `/`deep` | single enum (deep/desk) with canonical values; confirm `desktop` compatibility mapping |
| D10 | Legacy migration chain broken in WebUI | `app.py:4810-4814`; no call in `webui/main.py`; test 1252-1264 | ≤1.6.5 users lose settings and logs; old pointer/TEMP left behind | restore migration with backups in Stage 1 (ADR-005) |
| D11 | `theme` default mismatch and auto-light frame | `core.py:328`; `main.py:607`; `bridge.py:69`; `app.js:79-80` | native title bar defaults to dark while the page may follow a light system theme | have the frontend report the effective theme or unify auto resolution |
| D12 | `update_offered` includes a language tag; the fixture value `2.4.8+2.4.8` is not produced by current code | `core.py:745-763`; test 974-983; fixture `2.4.8+2.4.8` | switching language may re-offer the same release; an old value only causes one extra prompt | store a language-independent key; confirm legacy value handling |
| D13 | `update_dir`, `delete_installer`, `animations`, `language`, `tray_on_close` have no WebUI control or effect | `app.js`; `core.py:829`; test 1240-1264 | manual edits only; animations has no consumer at all; language cannot be switched in UI | explicitly deprecate or restore UI |
| D14 | `reset_settings` does not `_sync_autostart` and writes `pointer_default=false` | `core.py:1302-1314`; test 1005-1025 | autostart task lingers; next load flips pointer/draw_mouse | sync autostart on reset and write a stable marker |
| D15 | `window` geometry has no visible-area/multi-monitor validation; negative coords require `+-N` | `main.py:485-503`; `bridge.py:173-188` | window can restore off-screen; poor manual-edit tolerance | parse signed coordinates and clamp to the visible area in Rust |
| D16 | No cross-process lock; crashed `.tmp` leftovers; Python JSON accepts NaN/Infinity and duplicate keys | `settings.py:204-208`; single instance `main.py:556` | multi-instance write races; behavior differs from serde_json | add locking/pre-write check; fuzz defines NaN, duplicate-key, big-int policy |
| D17 | Open decisions | this document §6, ADR-005 | affects schema v1 and migration implementation | confirm: theme/auto_extra persistence; install_apk/delete_installer/tray_on_close/animations fate; first-run pointer fix; schema_version downgrade; legacy migration restoration; canonical vdd_off_mode |
