"""End-to-end regression tests for tools/vdd_install_cmd.bat.

Covers the stage 4 leftovers MINOR-01 (success needs the owned node to be
started and healthy), ADR-006 ownership and the GAP-03 automated fallback.

Every test executes the real batch file with cmd.exe.  The external programs
it runs (pnputil, reg, certutil, nefcon, whoami, timeout) are replaced with
small .cmd stubs that come first on PATH and read their data from files in a
temporary directory.  Nothing here needs elevation and nothing touches the
real device tree, a real display, the real registry or the certificate store.

Run from the repository root:

    python -m unittest tests.test_vdd_install_cmd -v
"""
from __future__ import annotations

import os
import subprocess
import tempfile
import types
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
BAT_RELATIVE = os.path.join("tools", "vdd_install_cmd.bat")
BAT = REPO_ROOT / BAT_RELATIVE

HWID = "Root\\MttVDD"
DISPLAY_CLASS_GUID = "{4d36e968-e325-11ce-bfc1-08002be10318}"
OTHER_CLASS_GUID = "{4d36e972-e325-11ce-bfc1-08002be10318}"

# First token values taken from tools/tmp/stage4-verify/logs/
# pnputil-display-properties.utf8.txt (a healthy node and the disabled node).
DN_STARTED_CLEAN = "0x0180200B (25174027)"  # DN_STARTED, DN_HAS_PROBLEM clear
DN_STARTED_WITH_PROBLEM = "0x01802409 (25175049)"  # DN_STARTED + DN_HAS_PROBLEM
DN_CLEAN_NOT_STARTED = "0x01802002 (25174018)"  # DN_STARTED clear, no problem bit
DN_DISABLED = "0x01802401 (25175041)"  # DN_HAS_PROBLEM, DN_STARTED clear
PROBLEM_OK = "0x00000000 (0)"
PROBLEM_DISABLED = "0x00000016 (22)"

ROOT_KEY = r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Enum\ROOT\DISPLAY\0001"
REG_ROOT_PATH = r"HKLM\SYSTEM\CurrentControlSet\Enum\ROOT"

DONE_MARKER = "=== VDD install (cmd fallback) done ==="

# ---------------------------------------------------------------------------
# Synthetic pnputil / reg fixtures (same layout as the real capture)
# ---------------------------------------------------------------------------


def pnp_block(
    instance,
    hardware_ids,
    *,
    devnode=DN_STARTED_CLEAN,
    problem=PROBLEM_OK,
    status="Started",
    description="MttVDD Device",
    compatible_ids=None,
    omit_state=False,
    localized=False,
):
    """One 'pnputil /enum-devices /properties' device block, as text."""
    if localized:
        lab_instance, lab_desc, lab_class = "\u5b9e\u4f8b ID:", "\u8bbe\u5907\u63cf\u8ff0:", "\u7c7b\u540d:"
        lab_guid, lab_status, lab_driver, lab_props = (
            "\u7c7b GUID:",
            "\u72b6\u6001:",
            "\u9a71\u52a8\u7a0b\u5e8f:",
            "\u5c5e\u6027:",
        )
    else:
        lab_instance, lab_desc, lab_class = "Instance ID:", "Device Description:", "Class Name:"
        lab_guid, lab_status, lab_driver, lab_props = (
            "Class GUID:",
            "Status:",
            "Driver Name:",
            "Properties:",
        )
    lines = [
        "%s                %s" % (lab_instance, instance),
        "%s         %s" % (lab_desc, description),
        "%s                 Display" % lab_class,
        "%s                 %s" % (lab_guid, DISPLAY_CLASS_GUID),
        "%s                     %s" % (lab_status, status),
        "%s                oem42.inf" % lab_driver,
        lab_props,
        "    DEVPKEY_Device_DeviceDesc [String]:",
        "        " + description,
        "    DEVPKEY_Device_HardwareIds [String List]:",
    ]
    lines.extend("        " + h for h in hardware_ids)
    lines.extend(["    DEVPKEY_Device_Class [String]:", "        Display"])
    if compatible_ids is not None:
        lines.append("    DEVPKEY_Device_CompatibleIds [String List]:")
        lines.extend("        " + c for c in compatible_ids)
    lines.extend(["    DEVPKEY_Device_InstanceId [String]:", "        " + instance])
    if not omit_state:
        lines.extend(
            [
                "    DEVPKEY_Device_DevNodeStatus [UINT32]:",
                "        " + devnode,
                "    DEVPKEY_Device_ProblemCode [UINT32]:",
                "        " + problem,
            ]
        )
    lines.extend(
        [
            "    DEVPKEY_Device_UpperFilters [String List]:",
            "        IndirectKmd",
            "    DEVPKEY_Device_Service [String]:",
            "        WUDFRd",
        ]
    )
    return "\n".join(lines)


def pnp_output(*blocks):
    return "Microsoft PnP Utility\n\n" + "\n\n".join(blocks) + "\n"


def registry_root(*entries):
    """Text of 'reg query ... /s /v HardwareID'.

    Each entry is (key, raw data of the REG_MULTI_SZ value).
    """
    parts = []
    for key, data in entries:
        parts.append(key)
        parts.append("    HardwareID    REG_MULTI_SZ    " + data)
    return "\n\n".join(parts) + "\n"


def _cmd_text(text):
    return text.replace("\n", "\r\n").encode("ascii")


# ---------------------------------------------------------------------------
# Stubs.  They only talk to files below the per-test temporary directory.
# ---------------------------------------------------------------------------

STUB_WHOAMI = """@echo off
>>"%FAKE_CALLS%" echo whoami %*
if not "%FAKE_ELEVATED%"=="0" echo Mandatory Label\\High Mandatory Level    Label    S-1-16-12288
exit /b 0
"""

STUB_CERTUTIL = """@echo off
>>"%FAKE_CALLS%" echo certutil %*
exit /b 0
"""

STUB_TIMEOUT = """@echo off
>>"%FAKE_CALLS%" echo timeout %*
exit /b 0
"""

STUB_NEFCON = """@echo off
>>"%FAKE_CALLS%" echo nefcon %*
if /i "%~1"=="install" exit /b %FAKE_NEF_INSTALL_RC%
exit /b %FAKE_NEF_REMOVE_RC%
"""

STUB_PNPUTIL = """@echo off
>>"%FAKE_CALLS%" echo pnputil %*
set "FAKE_MODE=ids"
for %%A in (%*) do if /i "%%A"=="/properties" set "FAKE_MODE=props"
if "%FAKE_MODE%"=="props" goto :props
echo Microsoft PnP Utility
echo Instance ID: fake-deviceids-listing log-only
exit /b 0
:props
if defined FAKE_PNP_FILE type "%FAKE_PNP_FILE%"
exit /b %FAKE_PNP_RC%
"""

STUB_REG = """@echo off
>>"%FAKE_CALLS%" echo reg %*
echo %* | findstr /i /c:"/s " >nul
if not errorlevel 1 goto :roots
echo %* | findstr /i /c:"ClassGUID" >nul
if not errorlevel 1 goto :classguid
echo %* | findstr /i /c:"ConfigFlags" >nul
if not errorlevel 1 goto :configflags
exit /b 1
:roots
type "%FAKE_REG_ROOT%"
exit /b %FAKE_REG_ROOT_RC%
:classguid
if not defined FAKE_REG_CLASS_GUID goto :missing
echo.
echo HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Enum\\ROOT\\DISPLAY\\0001
echo     ClassGUID    REG_SZ    %FAKE_REG_CLASS_GUID%
echo.
exit /b 0
:configflags
if not "%FAKE_REG_CF_RC%"=="0" goto :missing
echo.
echo HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Enum\\ROOT\\DISPLAY\\0001
echo     ConfigFlags    REG_DWORD    %FAKE_REG_CF_DATA%
echo.
exit /b 0
:missing
echo ERROR: The system was unable to find the specified registry key or value.
exit /b 1
"""


def _settings_xml():
    return "\n".join(
        [
            '<?xml version="1.0" encoding="utf-8"?>',
            "<SoftwareHdr>",
            "  <monitors>",
            "    <monitor>",
            "      <resolution>1920, 1080</resolution>",
            "      <g_refresh_rate>60</g_refresh_rate>",
            "      <g_refresh_rate>120</g_refresh_rate>",
            "    </monitor>",
            "  </monitors>",
            "</SoftwareHdr>",
            "",
        ]
    )


class VddInstallCmdTests(unittest.TestCase):
    maxDiff = None

    @classmethod
    def setUpClass(cls):
        if os.name != "nt":
            raise unittest.SkipTest("vdd_install_cmd.bat only runs on Windows")
        if not BAT.is_file():
            raise AssertionError("missing " + str(BAT))

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="droidextend-vdd-cmd-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    # -- harness ----------------------------------------------------------

    def _run(
        self,
        name,
        *,
        pnp_text,
        pnp_rc=0,
        reg_root_text="",
        reg_root_rc=1,
        reg_class_guid=DISPLAY_CLASS_GUID,
        reg_cf_data="0x0",
        reg_cf_rc=0,
        nef_install_rc=0,
        nef_remove_rc=0,
        elevated=True,
    ):
        base = self.root / name
        bin_dir = base / "bin"
        src = base / "src"
        dest = base / "dest"
        local_temp = base / "temp"
        for directory in (bin_dir, src, local_temp):
            directory.mkdir(parents=True, exist_ok=True)

        for filename, stub in (
            ("whoami.cmd", STUB_WHOAMI),
            ("certutil.cmd", STUB_CERTUTIL),
            ("timeout.cmd", STUB_TIMEOUT),
            ("pnputil.cmd", STUB_PNPUTIL),
            ("reg.cmd", STUB_REG),
        ):
            (bin_dir / filename).write_bytes(_cmd_text(stub))
        nef = base / "nefcon-stub.cmd"
        nef.write_bytes(_cmd_text(STUB_NEFCON))

        (src / "MttVDD.inf").write_text("DriverVer = 01/01/2024,1.0.0.0\n", encoding="ascii")
        (src / "mttvdd.cat").write_text("stub catalog - certutil is stubbed\n", encoding="ascii")
        (src / "signer.cer").write_text("stub signer - certutil is stubbed\n", encoding="ascii")
        (src / "vdd_settings.xml").write_text(_settings_xml(), encoding="ascii")

        pnp_file = base / "pnputil-properties.txt"
        pnp_file.write_bytes((pnp_text or "").encode("utf-8"))
        reg_root_file = base / "reg-root.txt"
        reg_root_file.write_bytes((reg_root_text or "").encode("utf-8"))
        calls = base / "calls.log"
        log = base / "install.log"

        env = dict(os.environ)
        for key in list(env):
            if key.upper().startswith("FAKE_"):
                del env[key]
        system_root = env.get("SystemRoot", r"C:\Windows")
        env["PATH"] = os.pathsep.join(
            [str(bin_dir), os.path.join(system_root, "System32"), system_root]
        )
        if ".CMD" not in env.get("PATHEXT", "").upper():
            env["PATHEXT"] = env.get("PATHEXT", ".COM;.EXE;.BAT") + ";.CMD"
        env["TEMP"] = str(local_temp)
        env["TMP"] = str(local_temp)
        env.update(
            {
                "FAKE_CALLS": str(calls),
                "FAKE_ELEVATED": "1" if elevated else "0",
                "FAKE_PNP_FILE": str(pnp_file),
                "FAKE_PNP_RC": str(pnp_rc),
                "FAKE_REG_ROOT": str(reg_root_file),
                "FAKE_REG_ROOT_RC": str(reg_root_rc),
                "FAKE_REG_CLASS_GUID": reg_class_guid,
                "FAKE_REG_CF_DATA": reg_cf_data,
                "FAKE_REG_CF_RC": str(reg_cf_rc),
                "FAKE_NEF_INSTALL_RC": str(nef_install_rc),
                "FAKE_NEF_REMOVE_RC": str(nef_remove_rc),
            }
        )

        completed = subprocess.run(
            [
                env.get("ComSpec", "cmd.exe"),
                "/d",
                "/c",
                BAT_RELATIVE,
                str(src),
                str(nef),
                str(dest),
                str(log),
            ],
            cwd=str(REPO_ROOT),
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=180,
        )
        return types.SimpleNamespace(
            rc=completed.returncode,
            log=log.read_bytes().decode("utf-8", errors="replace") if log.exists() else "",
            calls=calls.read_bytes().decode("utf-8", errors="replace") if calls.exists() else "",
            output=completed.stdout.decode("utf-8", errors="replace"),
        )

    def _assert_rc(self, res, expected):
        self.assertEqual(
            res.rc,
            expected,
            "exit code\n--- log ---\n%s\n--- calls ---\n%s\n--- console ---\n%s"
            % (res.log, res.calls, res.output),
        )

    def _assert_failed(self, res, expected):
        self._assert_rc(res, expected)
        self.assertIn("failed, code %d" % expected, res.log)
        self.assertNotIn(DONE_MARKER, res.log)
        self.assertTrue(res.output.strip(), "the script should print something on failure")

    # -- sanity: the stubs really shadow the real tools --------------------

    def test_00_stubs_shadow_real_tools(self):
        base = self.root / "shadow"
        bin_dir = base / "bin"
        bin_dir.mkdir(parents=True)
        for filename, stub in (
            ("whoami.cmd", STUB_WHOAMI),
            ("certutil.cmd", STUB_CERTUTIL),
            ("timeout.cmd", STUB_TIMEOUT),
            ("pnputil.cmd", STUB_PNPUTIL),
            ("reg.cmd", STUB_REG),
        ):
            (bin_dir / filename).write_bytes(_cmd_text(stub))
        env = dict(os.environ)
        system_root = env.get("SystemRoot", r"C:\Windows")
        env["PATH"] = os.pathsep.join(
            [str(bin_dir), os.path.join(system_root, "System32"), system_root]
        )
        for tool in ("certutil", "pnputil", "reg", "whoami", "timeout"):
            out = subprocess.run(
                [env.get("ComSpec", "cmd.exe"), "/d", "/c", "where", tool],
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                timeout=60,
            )
            lines = out.stdout.decode("utf-8", errors="replace").splitlines()
            self.assertTrue(lines, "where %s printed nothing" % tool)
            self.assertTrue(
                lines[0].lower().startswith(str(bin_dir).lower()),
                "real tool would have been used first: %s" % lines[0],
            )

    # -- MINOR-01: owned node state is part of the verdict -----------------

    def test_owned_started_node_is_success(self):
        pnp = pnp_output(
            pnp_block(
                r"PCI\VEN_1002&DEV_164E\4&b799193&0&0041",
                [r"PCI\VEN_1002&DEV_164E"],
                description="AMD Radeon(TM) Graphics",
            ),
            pnp_block(r"ROOT\DISPLAY\0000", [r"ROOT\DISPLAY\0000"], description="GameViewer Virtual Display"),
            pnp_block(
                r"ROOT\DISPLAY\0001",
                [HWID],
                devnode=DN_STARTED_CLEAN,
                problem=PROBLEM_OK,
                status="Started",
                description="Virtual Display Driver",
            ),
        )
        res = self._run("success", pnp_text=pnp, reg_root_rc=1)
        self._assert_rc(res, 0)
        self.assertIn(DONE_MARKER, res.log)
        self.assertNotIn("failed, code", res.log)
        self.assertIn("elevated = yes", res.log)
        self.assertIn("owned PnP node is healthy: instance ROOT\\DISPLAY\\0001", res.log)
        self.assertIn("owned PnP display node is started and healthy", res.log)
        self.assertIn("nefcon exit code is 0", res.log)
        self.assertIn("nefcon install exit = 0", res.log)
        self.assertIn("nefcon install ", res.calls)
        self.assertIn("certutil -addstore -f TrustedPublisher", res.calls)
        # a valid /properties list decides alone: no registry fallback here
        self.assertNotIn("HardwareID", res.calls)
        self.assertNotIn("registry node state", res.log)

    def test_owned_disabled_node_fails_even_when_nefcon_exits_zero(self):
        # Shape of the real capture: our node is present but Disabled.
        pnp = pnp_output(
            pnp_block(r"ROOT\DISPLAY\0000", [r"ROOT\DISPLAY\0000"], description="GameViewer Virtual Display"),
            pnp_block(
                r"ROOT\DISPLAY\0001",
                [HWID],
                devnode=DN_DISABLED,
                problem=PROBLEM_DISABLED,
                status="Disabled",
                description="Virtual Display Driver",
            ),
            pnp_block(r"ROOT\DISPLAY\0002", [r"ROOT\DISPLAY\0002"], description="MuMu Virtual Display"),
        )
        res = self._run("disabled", pnp_text=pnp, nef_install_rc=0)
        self._assert_failed(res, 5)
        self.assertIn("owned PnP node is NOT healthy: instance ROOT\\DISPLAY\\0001", res.log)
        self.assertIn("DN_STARTED is not set", res.log)
        self.assertIn("DN_HAS_PROBLEM is set", res.log)
        self.assertIn("problem code 22", res.log)
        self.assertIn("Status label Disabled", res.log)
        self.assertIn("owned display device exists but is NOT started/healthy - install not successful", res.log)
        self.assertNotIn("owned PnP display node is started and healthy", res.log)
        # the reason is printed to the console too, not only hidden in the log
        self.assertIn("ERROR: instance ROOT\\DISPLAY\\0001 is owned but not started/healthy", res.output)
        self.assertIn("Status label Disabled", res.output)

    def test_node_state_comes_from_devnode_and_problemcode_not_from_label(self):
        variants = [
            # name, status label, devnode, problem, expected exit, expected reason
            ("label_lying_started_but_disabled_state", "Started", DN_DISABLED, PROBLEM_DISABLED, 5, "DN_STARTED is not set"),
            ("started_bit_missing", "Started", DN_CLEAN_NOT_STARTED, PROBLEM_OK, 5, "DN_STARTED is not set"),
            ("started_but_problem_bit", "Started", DN_STARTED_WITH_PROBLEM, PROBLEM_DISABLED, 5, "DN_HAS_PROBLEM is set"),
            ("started_no_problem_bit_but_problemcode", "Started", DN_STARTED_CLEAN, "0x0000000A (10)", 5, "problem code 10"),
            # the decision ignores the Status label: canonical values win
            ("unusual_label_but_healthy_state", "Unknown", DN_STARTED_CLEAN, PROBLEM_OK, 0, None),
        ]
        for name, status, devnode, problem, expected, reason in variants:
            with self.subTest(name=name):
                pnp = pnp_output(
                    pnp_block(
                        r"ROOT\DISPLAY\0001",
                        [HWID],
                        devnode=devnode,
                        problem=problem,
                        status=status,
                    )
                )
                res = self._run(name, pnp_text=pnp)
                if expected == 0:
                    self._assert_rc(res, 0)
                    self.assertIn(DONE_MARKER, res.log)
                else:
                    self._assert_failed(res, 5)
                    self.assertIn(reason, res.log)
                    self.assertIn("is NOT started/healthy - install not successful", res.log)

    def test_owned_block_without_state_properties_fails(self):
        # The old stage 4 fixtures only had the id (no DevNodeStatus / ProblemCode).
        pnp = pnp_output(
            pnp_block(r"ROOT\DISPLAY\0001", [HWID], status="Started", omit_state=True)
        )
        res = self._run("nostate", pnp_text=pnp)
        self._assert_failed(res, 5)
        self.assertIn("owned PnP node is NOT healthy: instance ROOT\\DISPLAY\\0001", res.log)
        self.assertIn("DEVPKEY_Device_DevNodeStatus was not printed for this node", res.log)
        self.assertIn("DEVPKEY_Device_ProblemCode was not printed for this node", res.log)

    def test_other_block_state_is_not_borrowed(self):
        # A healthy foreign block next to our unhealthy block must not help.
        pnp = pnp_output(
            pnp_block(r"ROOT\DISPLAY\0000", ["ROOT\\DISPLAY\\0000"], devnode=DN_STARTED_CLEAN, problem=PROBLEM_OK),
            pnp_block(r"ROOT\DISPLAY\0001", [HWID], devnode=DN_DISABLED, problem=PROBLEM_DISABLED),
            pnp_block(r"ROOT\DISPLAY\0002", ["ROOT\\DISPLAY\\0002"], devnode=DN_STARTED_CLEAN, problem=PROBLEM_OK),
        )
        res = self._run("borrow", pnp_text=pnp)
        self._assert_failed(res, 5)
        self.assertIn("owned PnP node is NOT healthy: instance ROOT\\DISPLAY\\0001", res.log)
        self.assertNotIn("owned PnP node is healthy:", res.log)

    def test_healthy_owned_node_needs_nefcon_zero(self):
        pnp = pnp_output(pnp_block(r"ROOT\DISPLAY\0001", [HWID]))
        res = self._run("nefrc", pnp_text=pnp, nef_install_rc=7)
        self._assert_failed(res, 5)
        self.assertIn("nefcon install exit = 7", res.log)
        self.assertIn("owned display device is healthy but nefcon install exit = 7 - install not successful", res.log)
        self.assertNotIn(DONE_MARKER, res.log)

    def test_ownership_is_case_insensitive_exact_value(self):
        # ADR-006: full-string, case-insensitive comparison.
        for name, hwid_line in (("upper", "ROOT\\MTTVDD"), ("mixed", "root\\mtTvDd")):
            with self.subTest(name=name):
                pnp = pnp_output(pnp_block(r"ROOT\DISPLAY\0001", [hwid_line]))
                res = self._run("case-" + name, pnp_text=pnp)
                self._assert_rc(res, 0)
                self.assertIn(DONE_MARKER, res.log)

    def test_owned_block_with_multiple_hardware_ids_including_exact_value(self):
        pnp = pnp_output(
            pnp_block(r"ROOT\DISPLAY\0001", ["ROOT\\Other", HWID, "ROOT\\Third"])
        )
        res = self._run("multi-id", pnp_text=pnp)
        self._assert_rc(res, 0)

    def test_localized_pnputil_labels_do_not_change_the_verdict(self):
        healthy = pnp_output(
            pnp_block(r"ROOT\DISPLAY\0001", [HWID], localized=True, status="\u5df2\u542f\u52a8")
        )
        res = self._run("localized-ok", pnp_text=healthy)
        self._assert_rc(res, 0)
        self.assertIn("owned PnP node is healthy: instance ROOT\\DISPLAY\\0001", res.log)
        self.assertIn(DONE_MARKER, res.log)

        unhealthy = pnp_output(
            pnp_block(
                r"ROOT\DISPLAY\0001",
                [HWID],
                localized=True,
                devnode=DN_DISABLED,
                problem=PROBLEM_DISABLED,
            )
        )
        res = self._run("localized-bad", pnp_text=unhealthy)
        self._assert_failed(res, 5)
        self.assertIn("DN_STARTED is not set", res.log)
        self.assertIn("problem code 22", res.log)

    # -- ADR-006: foreign devices / decoys never count ---------------------

    def test_foreign_and_decoy_devices_only_fail(self):
        pnp = pnp_output(
            pnp_block(
                r"PCI\VEN_1002&DEV_164E\4&b799193&0&0041",
                [r"PCI\VEN_1002&DEV_164E"],
                description="AMD Radeon(TM) Graphics",
            ),
            pnp_block(r"ROOT\DISPLAY\0000", [r"ROOT\DISPLAY\0000"], description="GameViewer Virtual Display"),
            pnp_block(r"ROOT\DISPLAY\0002", [r"ROOT\DISPLAY\0002"], description="MuMu Virtual Display"),
            # a third-party display that calls itself "Virtual Display Driver"
            pnp_block(
                r"ROOT\DISPLAY\0003",
                [r"ROOT\DISPLAY\0003"],
                description="Virtual Display Driver",
            ),
            # look-alike ids: suffix, prefix, child, doubled value, case-less text
            pnp_block(r"ROOT\DISPLAY\0004", [r"Root\MttVDD-fake"]),
            pnp_block(r"ROOT\DISPLAY\0005", [r"Root\MttVDD2"]),
            pnp_block(r"ROOT\DISPLAY\0006", [r"Root\MttVDD\Child"]),
            pnp_block(r"ROOT\DISPLAY\0007", [r"Root\MttVDD, Root\OtherId"]),
            pnp_block(r"ROOT\DISPLAY\0008", [r"Other\Root\MttVDD"]),
            # Root\MttVDD only in another property (CompatibleIds), not HardwareIds
            pnp_block(r"ROOT\DISPLAY\0009", [r"ROOT\DISPLAY\0009"], compatible_ids=[HWID]),
        )
        res = self._run("decoys", pnp_text=pnp, nef_install_rc=0)
        self._assert_failed(res, 4)
        self.assertIn("no Display device with HardwareIds exactly Root\\MttVDD was found after install", res.log)
        self.assertNotIn("owned display device found", res.log)
        # the device list was readable: a stale registry key must not overrule it
        self.assertIn("registry fallback not used for a valid list", res.log)
        self.assertNotIn("HardwareID", res.calls)

    def test_valid_list_without_owner_does_not_use_registry_fallback(self):
        pnp = pnp_output(
            pnp_block(r"ROOT\DISPLAY\0000", [r"ROOT\DISPLAY\0000"], description="GameViewer Virtual Display")
        )
        reg = registry_root((ROOT_KEY, HWID))
        res = self._run(
            "valid-negative",
            pnp_text=pnp,
            reg_root_text=reg,
            reg_root_rc=0,
            reg_class_guid=DISPLAY_CLASS_GUID,
            reg_cf_data="0x0",
        )
        self._assert_failed(res, 4)
        self.assertIn("registry fallback not used for a valid list", res.log)
        self.assertNotIn("HardwareID", res.calls)
        self.assertNotIn("owned display device found", res.log)

    # -- registry fallback: it must read the CURRENT node state -----------

    def test_registry_fallback_owned_enabled_succeeds_but_only_claims_enabled(self):
        # pnputil is unavailable / unusable -> registry fallback.
        res = self._run(
            "reg-ok",
            pnp_text="Microsoft PnP Utility\n",
            pnp_rc=0,
            reg_root_text=registry_root((ROOT_KEY, HWID)),
            reg_root_rc=0,
            reg_cf_data="0x0",
            nef_install_rc=0,
        )
        self._assert_rc(res, 0)
        self.assertIn(DONE_MARKER, res.log)
        self.assertIn("checking registry HardwareID values", res.log)
        self.assertIn("owned display device found in registry: HardwareID is exactly Root\\MttVDD and ClassGUID is the Display class", res.log)
        self.assertIn("ConfigFlags", res.calls)
        self.assertIn("enabled per registry ConfigFlags", res.log)
        self.assertIn("the registry has no runtime started state", res.log)
        self.assertNotIn("owned PnP node is healthy", res.log)
        self.assertNotIn("owned PnP display node is started and healthy", res.log)
        self.assertTrue(res.calls.count("reg query") >= 3, res.calls)

    def test_registry_fallback_disabled_node_fails(self):
        res = self._run(
            "reg-disabled",
            pnp_text="Microsoft PnP Utility\n",
            reg_root_text=registry_root((ROOT_KEY, HWID)),
            reg_root_rc=0,
            reg_cf_data="0x1",
            nef_install_rc=0,
        )
        self._assert_failed(res, 5)
        self.assertIn("owned display device found in registry", res.log)
        self.assertIn("is NOT started/healthy - install not successful", res.log)
        self.assertIn("registry node state: registry node " + ROOT_KEY + " is disabled: ConfigFlags=0x1", res.log)
        self.assertIn("ERROR: registry node " + ROOT_KEY + " is disabled: ConfigFlags=0x1", res.output)
        self.assertNotIn("enabled per registry ConfigFlags", res.log)

    def test_registry_fallback_missing_or_unreadable_configflags_fails(self):
        variants = [
            ("missing", 1, "0x0", "has no readable ConfigFlags value - enabled state cannot be confirmed"),
            ("nonhex", 0, "garbage", "has an unreadable ConfigFlags value: garbage"),
        ]
        for name, cf_rc, cf_data, reason in variants:
            with self.subTest(name=name):
                res = self._run(
                    "reg-cf-" + name,
                    pnp_text="Microsoft PnP Utility\n",
                    reg_root_text=registry_root((ROOT_KEY, HWID)),
                    reg_root_rc=0,
                    reg_cf_rc=cf_rc,
                    reg_cf_data=cf_data,
                )
                self._assert_failed(res, 5)
                self.assertIn(reason, res.log)
                self.assertIn("is NOT started/healthy - install not successful", res.log)

    def test_registry_fallback_non_owned_nodes_fail(self):
        variants = [
            ("suffix", registry_root((ROOT_KEY, r"Root\MttVDD-fake")), DISPLAY_CLASS_GUID, None),
            ("child", registry_root((ROOT_KEY, r"Root\MttVDD\Child")), DISPLAY_CLASS_GUID, None),
            ("wrong-class", registry_root((ROOT_KEY, HWID)), OTHER_CLASS_GUID, None),
            # a multi-sz list with an extra value is not the exact HardwareID value
            ("extra-value", registry_root((ROOT_KEY, HWID + r" Root\OtherId")), DISPLAY_CLASS_GUID, None),
            # same value, but under a node of another class instead of Display
            ("wrong-class-and-id", registry_root((ROOT_KEY, r"Root\MttVDD-fake")), OTHER_CLASS_GUID, None),
        ]
        for name, reg, class_guid, _ in variants:
            with self.subTest(name=name):
                res = self._run(
                    "reg-nonowned-" + name,
                    pnp_text="Microsoft PnP Utility\n",
                    reg_root_text=reg,
                    reg_root_rc=0,
                    reg_class_guid=class_guid,
                )
                self._assert_failed(res, 4)
                self.assertNotIn("owned display device found", res.log)

    def test_failed_registry_query_is_not_evidence(self):
        # reg prints a matching block but exits non-zero: output must be dropped.
        res = self._run(
            "reg-rc",
            pnp_text="Microsoft PnP Utility\n",
            reg_root_text=registry_root((ROOT_KEY, HWID)),
            reg_root_rc=1,
            reg_cf_data="0x0",
        )
        self._assert_failed(res, 4)
        self.assertIn("registry HardwareID query exit = 1", res.log)
        self.assertIn("registry HardwareID query failed - its output is not used", res.log)
        self.assertNotIn("owned display device found", res.log)

    def test_nonzero_pnputil_exit_discards_its_output(self):
        # Even a perfect owned+healthy block is discarded when pnputil failed;
        # the registry is then consulted and (empty here) gives no owner.
        pnp = pnp_output(pnp_block(r"ROOT\DISPLAY\0001", [HWID]))
        res = self._run(
            "pnp-rc",
            pnp_text=pnp,
            pnp_rc=5,
            reg_root_text="",
            reg_root_rc=0,
        )
        self._assert_failed(res, 4)
        self.assertIn("pnputil properties exit = 5", res.log)
        self.assertIn("checking registry HardwareID values", res.log)
        self.assertNotIn("owned PnP node is healthy", res.log)
        self.assertNotIn("owned display device found", res.log)

    def test_registry_fallback_also_used_when_pnputil_exit_is_nonzero(self):
        # Same as above, but the registry now shows the enabled node.
        pnp = pnp_output(pnp_block(r"ROOT\DISPLAY\0001", [HWID]))
        res = self._run(
            "pnp-rc-fallback",
            pnp_text=pnp,
            pnp_rc=5,
            reg_root_text=registry_root((ROOT_KEY, HWID)),
            reg_root_rc=0,
            reg_cf_data="0x0",
        )
        self._assert_rc(res, 0)
        self.assertIn("checking registry HardwareID values", res.log)
        self.assertIn("enabled per registry ConfigFlags", res.log)
        self.assertNotIn("owned PnP node is healthy", res.log)

    # -- flow guards --------------------------------------------------------

    def test_not_elevated_exits_two_before_any_change(self):
        res = self._run("notadmin", pnp_text="", elevated=False)
        self._assert_failed(res, 2)
        self.assertIn("ERROR: not running as administrator", res.log)
        self.assertIn("whoami", res.calls)
        self.assertNotIn("nefcon", res.calls)
        self.assertNotIn("certutil", res.calls)
        self.assertNotIn("pnputil", res.calls)


if __name__ == "__main__":
    unittest.main()
