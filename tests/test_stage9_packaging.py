"""Stage 9 packaging/installer static checks (no admin, no build).

Covers the no-UAC parts of the stage 9 DoD: uninstall keeps user data by
default and removes autostart entries, /DELETEUSERDATA is opt-in, the APK
builder no longer auto-generates a signing key, xtask exposes the stage 9
commands and the Rust CI workflow runs the version consistency check.
"""

import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ISS = os.path.join(ROOT, "tools", "installer", "DroidExtend.iss")
BUILD_PY = os.path.join(ROOT, "android", "build.py")
XTASK_MAIN = os.path.join(ROOT, "rust", "xtask", "src", "main.rs")
RUST_YML = os.path.join(ROOT, ".github", "workflows", "rust.yml")


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def section(text, name):
    m = re.search(r"^\[" + re.escape(name) + r"\]\s*$", text, re.M)
    if not m:
        return ""
    rest = text[m.end():]
    nxt = re.search(r"^\[[^\]]+\]\s*$", rest, re.M)
    return rest[:nxt.start()] if nxt else rest


class IssUninstallPolicy(unittest.TestCase):
    def setUp(self):
        self.iss = read(ISS)

    def test_uninstall_delete_has_no_user_data_or_catch_all(self):
        sec = "\n".join(l for l in section(self.iss, "UninstallDelete").splitlines()
                        if not l.strip().startswith(";"))
        self.assertIn("_runtime", sec)
        self.assertIn("tmp", sec)
        for forbidden in ("settings.json", "DroidExtend.log", "data_dir.txt",
                          "updates", "logs", "diagnostics",
                          "cursor-profile.json", "LocalAppData", "{app}\\*"):
            self.assertNotIn(forbidden, sec, "UninstallDelete must keep " + forbidden)

    def test_confirm_uninstall_mentions_retention_and_flag(self):
        for line in self.iss.splitlines():
            if "ConfirmUninstall=" in line:
                self.assertIn("DELETEUSERDATA", line)
                self.assertIn("%1", line)

    def test_code_section_clears_autostart(self):
        code = section(self.iss, "Code")
        self.assertTrue(code.strip(), "[Code] section missing")
        self.assertIn("Software\\Microsoft\\Windows\\CurrentVersion\\Run", code)
        self.assertIn("RegDeleteValue", code)
        self.assertIn("schtasks.exe", code)
        self.assertIn("DroidExtend", code)

    def test_code_handles_deleteuserdata_and_never_deletes_token(self):
        code = section(self.iss, "Code")
        self.assertIn("/DELETEUSERDATA", code)
        # A bare DeleteFile(...github.token) would violate ADR-013.
        self.assertIsNone(re.search(r"DeleteFile\([^\n]*github\.token", code))
        self.assertIn("github.token", code)

    def test_uninstallrun_keeps_taskkill_and_cleanup_list(self):
        sec = section(self.iss, "UninstallRun")
        self.assertIn("taskkill.exe", sec)
        self.assertIn("DroidExtend.exe", sec)
        self.assertIn("uninstall-cleanup.txt", sec)

    def test_code_has_no_semicolon_comments_or_const_section(self):
        code = section(self.iss, "Code")
        for line in code.splitlines():
            self.assertFalse(line.strip().startswith(";"),
                             "Pascal comments must use //: " + line)
        self.assertNotRegex(code, r"(?m)^const\s*$")


class ApkKeystoreGuard(unittest.TestCase):
    def setUp(self):
        self.src = read(BUILD_PY)

    def test_no_auto_generated_signing_key(self):
        self.assertNotIn("-genkeypair", self.src)
        self.assertNotIn("generating keystore", self.src)
        self.assertNotRegex(self.src, r"java_tool\(jdk,\s*\"keytool\"\)")

    def test_missing_keystore_fails_with_guidance(self):
        self.assertIn("signing keystore not found", self.src)
        self.assertIn("INSTALL_FAILED_UPDATE_INCOMPATIBLE", self.src)
        self.assertIn("DX_KEYSTORE", self.src)
        self.assertIn("--debug", self.src)


class XtaskStage9Commands(unittest.TestCase):
    def setUp(self):
        self.src = read(XTASK_MAIN)

    def test_usage_documents_stage9_commands(self):
        self.assertIn("stage 9", self.src.lower())
        for cmd in ("verify-version", "hash", "build-info", "build", "release"):
            self.assertIn(cmd, self.src)

    def test_check_runs_version_consistency(self):
        body = self.src[self.src.index("fn cmd_check"):]
        body = body[:body.index("\nfn ")]
        self.assertIn("check_versions", body)
        self.assertIn("render_version_report", body)

    def test_sha256_is_self_contained(self):
        self.assertIn("sha256", self.src.lower())
        # No external hashing crate: the workspace builds offline with no new deps.
        cargo = read(os.path.join(ROOT, "rust", "xtask", "Cargo.toml"))
        self.assertNotIn("sha2", cargo)
        self.assertNotIn("ring", cargo)


class RustWorkflowStage9(unittest.TestCase):
    def setUp(self):
        self.yml = read(RUST_YML)

    def test_verify_version_is_a_required_step(self):
        self.assertRegex(self.yml, r"(?m)^\s*- name: xtask version, consistency check")
        self.assertIn("cargo run -p xtask -- verify-version", self.yml)
        self.assertIn("cargo run -p xtask -- hash Cargo.toml --json", self.yml)

    def test_dry_run_step_is_informational(self):
        idx = self.yml.index("build/release dry-run plans")
        block = self.yml[max(0, idx - 120):idx + 600]
        self.assertIn("continue-on-error: true", block)
        self.assertIn("--dry-run", block)

    def test_baseline_steps_still_present(self):
        for needle in ("cargo fmt --all -- --check",
                       "cargo clippy --workspace --all-targets -- -D warnings",
                       "cargo test --workspace --all-targets",
                       "cargo run -p xtask -- check"):
            self.assertIn(needle, self.yml)

    def test_paths_trigger_on_version_sources(self):
        for p in ("host/version.py", "android/AndroidManifest.xml",
                  "tools/installer/DroidExtend.iss", "tests/test_rust_settings_interop.py"):
            self.assertGreaterEqual(self.yml.count(p), 2, p)


if __name__ == "__main__":
    unittest.main()
