"""Beta release-note warning tests for tools/release.py.

The owner requires every beta / prerelease page to start with exactly three
identical lines:

    ⚠️极度不建议更新该beta版

release.py must enforce that prefix even when a notes file forgets it, and must
not turn the warning into the commit subject.
"""
import os
import sys
import unittest

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_TOOLS = os.path.join(_ROOT, "tools")
if _TOOLS not in sys.path:
    sys.path.insert(0, _TOOLS)

import release  # noqa: E402

WARNING = "⚠️极度不建议更新该beta版"


class BetaWarningTests(unittest.TestCase):
    def test_warning_constant_is_exact(self):
        self.assertEqual(release.BETA_WARNING, WARNING)
        self.assertEqual(release.BETA_WARNING_LINES, 3)

    def test_is_beta_release(self):
        self.assertTrue(release.is_beta_release("3.0.0-beta.3", False))
        self.assertTrue(release.is_beta_release("3.0.0-beta.3", True))
        self.assertTrue(release.is_beta_release("3.0.0", True))
        self.assertFalse(release.is_beta_release("3.0.0", False))
        self.assertFalse(release.is_beta_release("2.4.9", False))

    def test_prepends_three_warning_lines(self):
        notes = "# 3.0.0-beta.3 —— 阶段 2 预发布\n\n正文\n"
        out = release.ensure_beta_warning(notes)
        lines = out.split("\n")
        self.assertEqual(lines[:3], [WARNING, WARNING, WARNING])
        self.assertEqual(lines[3], "# 3.0.0-beta.3 —— 阶段 2 预发布")
        self.assertIn("正文", out)

    def test_does_not_duplicate_existing_warning(self):
        notes = "\n".join([WARNING, WARNING, WARNING, "# Title", "body"]) + "\n"
        out = release.ensure_beta_warning(notes)
        self.assertEqual(out.count(WARNING), 3)
        self.assertTrue(out.startswith(WARNING + "\n" + WARNING + "\n" + WARNING + "\n# Title"))

    def test_collapses_extra_warning_and_leading_blank_lines(self):
        notes = "\n\n" + "\n".join([WARNING] * 5) + "\n\n# Title\nbody\n"
        out = release.ensure_beta_warning(notes)
        self.assertEqual(out.count(WARNING), 3)
        self.assertEqual(out.split("\n")[3], "# Title")

    def test_crlf_notes_are_normalised(self):
        out = release.ensure_beta_warning("# Title\r\nbody\r\n")
        self.assertNotIn("\r", out)
        self.assertEqual(out.split("\n")[:4], [WARNING, WARNING, WARNING, "# Title"])

    def test_normalize_only_applies_to_beta_or_prerelease(self):
        notes = "# 2.4.9\nbody\n"
        out, prefixed = release.normalize_release_notes(notes, "2.4.9", False)
        self.assertFalse(prefixed)
        self.assertEqual(out, notes)
        out, prefixed = release.normalize_release_notes(notes, "3.0.0-beta.3", False)
        self.assertTrue(prefixed)
        self.assertEqual(out.count(WARNING), 3)
        out, prefixed = release.normalize_release_notes(notes, "3.0.0", True)
        self.assertTrue(prefixed)
        self.assertEqual(out.count(WARNING), 3)

    def test_commit_subject_skips_warning_lines(self):
        notes = "\n".join([WARNING, WARNING, WARNING, "", "# 3.0.0-beta.3 —— 阶段 2 预发布备份", "body"])
        self.assertEqual(
            release.commit_subject_from_notes(notes),
            "3.0.0-beta.3 —— 阶段 2 预发布备份",
        )

    def test_commit_subject_falls_back_when_only_warnings(self):
        self.assertEqual(
            release.commit_subject_from_notes("\n".join([WARNING] * 3), "Release 3.0.0-beta.3"),
            "Release 3.0.0-beta.3",
        )
        self.assertEqual(release.commit_subject_from_notes("", "Release X"), "Release X")


if __name__ == "__main__":
    unittest.main()
