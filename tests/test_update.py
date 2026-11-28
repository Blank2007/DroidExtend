"""Version and asset rules of the updater, which decide three things:

* whether a release is newer than this build (pre-releases included),
* which asset is the installer,
* whether a URL is safe to download from.

Getting any of them wrong is either a missed update or an updater that runs
something it should not, and all three are pure functions, so CI can check them.
"""
import os
import sys
import unittest

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_HOST = os.path.join(_ROOT, "host")
if _HOST not in sys.path:
    sys.path.insert(0, _HOST)

import update  # noqa: E402  (after the path fix above)


class VersionTests(unittest.TestCase):

    def test_parse_reads_the_numbers(self):
        self.assertEqual(update.parse("v2.4.5"), (2, 4, 5))
        self.assertEqual(update.parse("2.4"), (2, 4))
        self.assertEqual(update.parse(""), (0,))
        self.assertEqual(update.parse(None), (0,))

    def test_pre_release_detection(self):
        self.assertTrue(update.is_pre("2.4.5-beta"))
        self.assertTrue(update.is_pre("2.4.5-beta3"))
        self.assertTrue(update.is_pre("2.4.5-rc1"))
        self.assertFalse(update.is_pre("2.4.5"))

    def test_the_release_outranks_its_own_beta(self):
        self.assertGreater(update.ver_key("2.4.5"), update.ver_key("2.4.5-beta"))
        self.assertLess(update.ver_key("2.4.5-beta"), update.ver_key("2.4.5"))

    def test_ten_is_newer_than_nine(self):
        self.assertGreater(update.ver_key("2.10.0"), update.ver_key("2.9.9"))

    def test_beta_counter_is_not_a_version_component(self):
        # 2.4.5-beta2 must not look newer than the 2.4.5 release that follows it.
        self.assertEqual(update.ver_key("2.4.5-beta2"), update.ver_key("2.4.5-beta"))
        self.assertLess(update.ver_key("2.4.5-beta2"), update.ver_key("2.4.5"))

    def test_newer(self):
        self.assertTrue(update.newer("2.4.5", "2.4.4"))
        self.assertFalse(update.newer("2.4.4", "2.4.4"))
        self.assertFalse(update.newer("2.4.3", "2.4.4"))
        self.assertTrue(update.newer("2.4.5", "2.4.5-beta"))
        self.assertFalse(update.newer("2.4.5-beta", "2.4.5"))
        self.assertFalse(update.newer("", "2.4.4"))

    def test_a_beta_user_hears_about_the_next_beta(self):
        self.assertTrue(update.newer("2.4.5-beta2", "2.4.5-beta"))
        # ...but is not nagged about the one they are already running.
        self.assertFalse(update.newer("2.4.5-beta", "2.4.5-beta"))


class AssetTests(unittest.TestCase):

    def test_checksum_is_read_out_of_the_release_notes(self):
        sha = "D06C3C627F55569105A0DA35FDAF7D0F1A3CEC6E06567131A0A5F807ED04BDEA"
        notes = ("| 安装包 / Setup | 41 477 616 B |\n"
                 "| DroidExtend-Setup-2.4.5.exe | 41 477 616 | " + sha + " |\n"
                 "| DroidExtend.apk | 153 891 | 0E9F4FB665B1F9876161FF2C8F6BAD02"
                 "C82823999ED9BCD93F704669108A9E8F |\n")
        self.assertEqual(update.sha_from_notes(notes, "DroidExtend-Setup-2.4.5.exe"),
                         sha.lower())
        self.assertEqual(update.sha_from_notes(notes, "DroidExtend-Setup-9.9.9.exe"), "")
        self.assertEqual(update.sha_from_notes("", "DroidExtend-Setup-2.4.5.exe"), "")

    def test_only_the_setup_is_the_installer(self):
        data = {"assets": [
            {"name": "DroidExtend.apk", "size": 1},
            {"name": "DroidExtend-Setup-2.4.5.exe", "size": 2},
            {"name": "notes.txt", "size": 3},
        ]}
        self.assertEqual(update.pick_asset(data)["name"], "DroidExtend-Setup-2.4.5.exe")
        self.assertIsNone(update.pick_asset({"assets": []}))
        self.assertIsNone(update.pick_asset({}))

    def test_download_hosts_are_an_allowlist(self):
        self.assertTrue(update.host_ok("https://github.com/Blank2007/x/releases/y.exe"))
        self.assertTrue(update.host_ok(
            "https://objects.githubusercontent.com/a/b?c=d"))
        # Plain http, or anywhere else: never.
        self.assertFalse(update.host_ok("http://github.com/x/y.exe"))
        self.assertFalse(update.host_ok("https://evil.example.com/x.exe"))
        self.assertFalse(update.host_ok("https://github.com.evil.example.com/x.exe"))
        self.assertFalse(update.host_ok(""))
        self.assertFalse(update.host_ok("not a url"))


if __name__ == "__main__":
    unittest.main()
