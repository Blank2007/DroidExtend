package com.droidextend;

/**
 * Plain-JVM checks for the update logic that does not need Android:
 * UpdateSemver, UpdateChecksum and UpdateParser (with org.json on the classpath).
 *
 * Not part of xtask's JVM_SUITES list (that list lives in rust/xtask/src/build.rs);
 * compile and run by hand, for example:
 *   javac -encoding UTF-8 -cp json-20240303.jar -d out ^
 *       src/com/droidextend/UpdateInfo.java src/com/droidextend/UpdateSemver.java ^
 *       src/com/droidextend/UpdateChecksum.java src/com/droidextend/UpdateResult.java ^
 *       src/com/droidextend/UpdateParser.java test/UpdateLogicTest.java
 *   java -cp "out;json-20240303.jar" com.droidextend.UpdateLogicTest
 */
public final class UpdateLogicTest {

    private static int checks;
    private static int failed;

    private static void check(boolean ok, String name) {
        checks++;
        if (!ok) {
            failed++;
            System.out.println("FAIL " + name);
        }
    }

    private static void eq(Object got, Object want, String name) {
        boolean ok = got == null ? want == null : got.equals(want);
        check(ok, name + " (got " + got + " want " + want + ")");
    }

    private static final String HEX_A =
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    private static final String HEX_B =
            "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    private static String release(String tag, String name, boolean prerelease, boolean draft,
                                  String publishedAt, String notes, String assetsJson, String extra) {
        return "{"
                + "\"tag_name\":\"" + tag + "\","
                + "\"name\":\"" + name + "\","
                + "\"prerelease\":" + prerelease + ","
                + "\"draft\":" + draft + ","
                + "\"published_at\":" + (publishedAt == null ? "null" : "\"" + publishedAt + "\"") + ","
                + "\"html_url\":\"https://github.com/Blank2007/DroidExtend/releases/tag/" + tag + "\","
                + "\"body\":" + (notes == null ? "null" : quote(notes)) + ","
                + extra
                + "\"assets\":[" + assetsJson + "]"
                + "}";
    }

    private static String asset(String name, long size, String digest, String url) {
        return "{"
                + "\"name\":\"" + name + "\","
                + "\"size\":" + size + ","
                + "\"digest\":" + (digest == null ? "null" : "\"" + digest + "\"") + ","
                + "\"browser_download_url\":\"" + url + "\""
                + "}";
    }

    /** Minimal JSON string quoting for test fixtures (handles \\, ", newlines and tabs). */
    private static String quote(String s) {
        StringBuilder b = new StringBuilder("\"");
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '\\': b.append("\\\\"); break;
                case '"': b.append("\\\""); break;
                case '\n': b.append("\\n"); break;
                case '\r': b.append("\\r"); break;
                case '\t': b.append("\\t"); break;
                default: b.append(c);
            }
        }
        return b.append('"').toString();
    }

    public static void main(String[] args) {
        semver();
        checksum();
        parser();
        System.out.println(failed == 0
                ? "UpdateLogicTest: " + checks + " checks passed"
                : "UpdateLogicTest: " + failed + " of " + checks + " checks FAILED");
        if (failed != 0) {
            System.exit(1);
        }
    }

    private static void semver() {
        eq(UpdateSemver.stripV("v3.5.0"), "3.5.0", "stripV v");
        eq(UpdateSemver.stripV("V3.5.0-beta.1"), "3.5.0-beta.1", "stripV V");
        eq(UpdateSemver.stripV("  v3.5.0  "), "3.5.0", "stripV trims");
        eq(UpdateSemver.stripV("3.5.0"), "3.5.0", "stripV without v");
        eq(UpdateSemver.stripV(null), "", "stripV null");

        check(UpdateSemver.newer("3.5.0", "3.4.0"), "3.5.0 > 3.4.0");
        check(UpdateSemver.newer("v3.5.0", "3.4.0"), "v3.5.0 > 3.4.0");
        check(!UpdateSemver.newer("3.4.0", "3.4.0"), "same version is not newer");
        check(!UpdateSemver.newer("v3.4.0", "3.4.0"), "same version with v is not newer");
        check(!UpdateSemver.newer("3.4.0", "3.4.1"), "older is not newer");
        check(UpdateSemver.newer("3.10.0", "3.9.9"), "numeric compare 10 > 9");
        check(!UpdateSemver.newer("3.9.9", "3.10.0"), "numeric compare 9 < 10");
        check(UpdateSemver.newer("4.0.0", "3.99.99"), "major bump");
        check(!UpdateSemver.newer("3.4", "3.4.0"), "missing patch equals zero");

        // Prereleases: same numeric version sorts before its stable release.
        // Among two prereleases with the same numeric core the tails compare
        // identifier by identifier, semver style — the rule dx-update uses,
        // ported on purpose (see UpdateSemver docs).
        check(UpdateSemver.newer("3.5.0-beta.1", "3.4.0"), "beta of next version beats current stable");
        check(!UpdateSemver.newer("3.5.0-beta.1", "3.5.0"), "beta is older than its stable");
        check(UpdateSemver.newer("3.5.0", "3.5.0-beta.2"), "stable is newer than its beta");
        check(UpdateSemver.newer("3.4.0", "3.4.0-beta.1"), "stable is newer than same-version beta");
        check(!UpdateSemver.newer("3.4.0-beta.1", "3.4.0"), "beta of current version does not trigger a downgrade");
        check(UpdateSemver.newer("3.5.0-beta.10", "3.5.0-beta.2"), "beta.10 is newer than beta.2 (numeric identifier)");
        check(!UpdateSemver.newer("3.5.0-beta.2", "3.5.0-beta.10"), "beta.2 is older than beta.10");
        check(UpdateSemver.newer("3.5.0-rc.1", "3.5.0-beta.9"), "rc.1 is newer than beta.9");
        check(!UpdateSemver.newer("3.5.0-beta.9", "3.5.0-rc.1"), "beta.9 is older than rc.1");
        check(!UpdateSemver.newer("3.5.0-beta.1", "3.5.0-beta.1"), "identical prerelease is not newer");
        check(UpdateSemver.newer("3.5.0-beta.1", "3.4.0-beta.2"), "beta of next version > beta of previous");
        check(!UpdateSemver.newer("3.5.0-beta", "3.5.0-beta.0"), "beta is older than beta.0");
        check(UpdateSemver.newer("3.5.0-beta.0", "3.5.0-beta"), "beta.0 is newer than beta");
        check(UpdateSemver.newer("3.5.0-beta.1", "3.5.0-beta"), "beta.1 is newer than beta");
        check(!UpdateSemver.newer("3.5.0-beta", "3.5.0-beta.1"), "beta is not newer than beta.1");
        check(UpdateSemver.newer("3.6.0-beta.1", "3.5.0"), "beta of next minor");
        check(UpdateSemver.newer("3.5.0-1", "3.5.0-beta.1"), "non-prerelease suffix with a number counts as stable");
        eq(UpdateSemver.isPre("v3.5.0-beta.1"), true, "isPre beta");
        eq(UpdateSemver.isPre("3.5.0-rc.1"), true, "isPre rc");
        eq(UpdateSemver.isPre("v3.4.0"), false, "isPre stable");

        // Garbage never wins.
        check(!UpdateSemver.newer("", "3.4.0"), "empty latest");
        check(!UpdateSemver.newer(null, "3.4.0"), "null latest");
        check(!UpdateSemver.newer("nightly", "3.4.0"), "non-numeric latest");
        check(UpdateSemver.newer("3.5.0", "garbage"), "non-numeric current behaves as zero");
    }

    private static void checksum() {
        check(UpdateChecksum.isSha256Hex(HEX_A), "lowercase hex accepted");
        check(UpdateChecksum.isSha256Hex(HEX_A.toUpperCase()), "uppercase hex accepted");
        check(!UpdateChecksum.isSha256Hex(HEX_A.substring(1)), "63 chars rejected");
        check(!UpdateChecksum.isSha256Hex(HEX_A + "0"), "65 chars rejected");
        check(!UpdateChecksum.isSha256Hex("sha256:" + HEX_A), "prefixed hex is not raw");
        check(!UpdateChecksum.isSha256Hex(null), "null is not hex");

        eq(UpdateChecksum.digestSha("sha256:" + HEX_A.toUpperCase()), HEX_A, "digestSha normalises");
        eq(UpdateChecksum.digestSha("  sha256:" + HEX_A + "  "), HEX_A, "digestSha trims");
        eq(UpdateChecksum.digestSha("SHA256:" + HEX_A), HEX_A, "digestSha prefix case-insensitive");
        eq(UpdateChecksum.digestSha(HEX_B), HEX_B, "digestSha raw hex without prefix");
        eq(UpdateChecksum.digestSha("md5:" + HEX_A), "", "digestSha rejects md5");
        eq(UpdateChecksum.digestSha("sha256:short"), "", "digestSha rejects short");
        eq(UpdateChecksum.digestSha(null), "", "digestSha null");
        eq(UpdateChecksum.digestSha(""), "", "digestSha empty");

        String table = "# DroidExtend 3.5.0\n\nbody text\n\n### 校验\n\n"
                + "| 文件 | 大小 | SHA256 |\n|---|---|---|\n"
                + "| `DroidExtend.apk` | 12 bytes | `" + HEX_A.toUpperCase() + "` |\n"
                + "| `DroidExtend-Setup-3.5.0.exe` | 345 bytes | `" + HEX_B + "` |\n";
        eq(UpdateChecksum.shaFromNotes(table, "DroidExtend.apk"), HEX_A, "shaFromNotes picks the apk row, lowercased");
        eq(UpdateChecksum.shaFromNotes(table, "DroidExtend-Setup-3.5.0.exe"), HEX_B, "shaFromNotes picks the exe row");
        eq(UpdateChecksum.shaFromNotes(table, "DroidExtend-3.5.0.apk"), "", "shaFromNotes needs the exact asset name");
        eq(UpdateChecksum.shaFromNotes("no table here\nDroidExtend.apk " + HEX_A, "DroidExtend.apk"), HEX_A, "shaFromNotes scans any line mentioning the asset name");
        eq(UpdateChecksum.shaFromNotes("| `DroidExtend.apk` | 1 bytes | `" + HEX_A.substring(1) + "` |", "DroidExtend.apk"), "", "shaFromNotes rejects short hashes");
        eq(UpdateChecksum.shaFromNotes("| `DroidExtend.apk` | 1 bytes | `" + HEX_A + "` |", null), "", "shaFromNotes null asset");
        eq(UpdateChecksum.shaFromNotes(null, "DroidExtend.apk"), "", "shaFromNotes null notes");
        // A row for another file must not borrow a neighbouring row's hash.
        String twoRows = "| `Other.apk` | 1 | `" + HEX_B + "` |\n| `DroidExtend.apk` | 1 | n/a |\n";
        eq(UpdateChecksum.shaFromNotes(twoRows, "DroidExtend.apk"), "", "shaFromNotes does not cross rows");
    }

    private static final String API = "https://api.github.com/repos/Blank2007/DroidExtend/releases/assets/1";
    private static final String DL = "https://github.com/Blank2007/DroidExtend/releases/download/v3.5.0-beta.1/DroidExtend.apk";

    private static void parser() {
        String notes35 = "## 3.5.0-beta.1\n\n- 应用内检查更新 (in-app update)\n- 修复若干问题\n";
        String stable = release("v3.4.0", "3.4.0", false, false, "2026-11-01T10:00:00Z", "stable notes",
                asset("DroidExtend.apk", 1000, "sha256:" + HEX_A, "https://github.com/Blank2007/DroidExtend/releases/download/v3.4.0/DroidExtend.apk"), "");
        String beta = release("v3.5.0-beta.1", "3.5.0-beta.1", true, false, "2026-12-20T09:30:00Z", notes35,
                asset("DroidExtend.apk", 2000, "sha256:" + HEX_B, DL) + "," + asset("DroidExtend-Setup-3.5.0-beta.1.exe", 5000, "sha256:" + HEX_A, "https://example.invalid/setup.exe"),
                "\"target_commitish\":\"main\",");
        String draft = release("v9.0.0", "9.0.0", true, true, null, "draft notes",
                asset("DroidExtend.apk", 9000, "sha256:" + HEX_A, "https://github.com/Blank2007/DroidExtend/releases/download/v9.0.0/DroidExtend.apk"), "");
        String noApk = release("v8.0.0", "8.0.0", true, false, "2026-12-21T00:00:00Z", "no apk",
                asset("DroidExtend-Setup-8.0.0.exe", 100, null, "https://example.invalid/a.exe") + "," + asset("DroidExtend.apk.sha256", 64, null, "https://example.invalid/a.sha256"), "");

        // Newest release is a prerelease → must be offered above the stable one.
        UpdateResult r = UpdateParser.parseReleases("[" + stable + "," + beta + "]", "3.4.0");
        check(r.ok, "prerelease listing parses");
        check(r.newer, "prerelease 3.5.0-beta.1 is newer than 3.4.0");
        check(r.error == null || r.error.isEmpty(), "no error on success");
        UpdateInfo i = r.info;
        eq(i.version, "3.5.0-beta.1", "version strips v");
        eq(i.tag, "v3.5.0-beta.1", "tag kept verbatim");
        eq(i.notes, notes35, "notes kept verbatim");
        eq(i.apkUrl, DL, "apk download url");
        eq(i.apkSize, 2000L, "apk size");
        eq(i.sha256, HEX_B, "sha256 from digest");
        eq(i.apkName, "DroidExtend.apk", "apk name");
        eq(i.prerelease, true, "prerelease flag");
        eq(i.publishedAt, "2026-12-20T09:30:00Z", "publishedAt");
        eq(i.htmlUrl, "https://github.com/Blank2007/DroidExtend/releases/tag/v3.5.0-beta.1", "html url");

        // includePrereleases=false (the default "测试版也算上" off): betas are skipped.
        UpdateResult stableOff = UpdateParser.parseReleases("[" + stable + "," + beta + "]", "3.4.0", false);
        check(stableOff.ok, "prereleases off still parses");
        check(!stableOff.newer, "beta not offered when prereleases are off");
        eq(stableOff.info.version, "3.4.0", "stable picked when prereleases are off");
        UpdateResult stableOffOld = UpdateParser.parseReleases("[" + stable + "," + beta + "]", "3.3.0", false);
        check(stableOffOld.ok && stableOffOld.newer, "older stable still sees the new stable with prereleases off");
        eq(stableOffOld.info.version, "3.4.0", "beta is not the answer with prereleases off");
        UpdateResult betaOn = UpdateParser.parseReleases("[" + stable + "," + beta + "]", "3.4.0", true);
        check(betaOn.ok && betaOn.newer, "includePrereleases=true offers the beta");
        eq(betaOn.info.version, "3.5.0-beta.1", "beta picked when prereleases are on");
        UpdateResult onlyBetaOff = UpdateParser.parseReleases("[" + beta + "]", "3.4.0", false);
        check(onlyBetaOff.ok && !onlyBetaOff.newer && onlyBetaOff.info == null,
                "only prereleases + off → nothing to offer, not a failure");
        UpdateResult betaCurrentOff = UpdateParser.parseReleases("[" + stable + "," + beta + "]", "3.5.0-beta.1", false);
        check(betaCurrentOff.ok && !betaCurrentOff.newer, "running a beta with prereleases off → no offer");

        // Already running the latest prerelease → nothing newer.
        UpdateResult same = UpdateParser.parseReleases("[" + beta + "," + stable + "]", "3.5.0-beta.1");
        check(same.ok, "same version parses");
        check(!same.newer, "latest is not newer than itself");
        eq(same.info.version, "3.5.0-beta.1", "info still describes the latest release");

        // Only the stable release exists → current stable is up to date.
        UpdateResult up = UpdateParser.parseReleases("[" + stable + "]", "3.4.0");
        check(up.ok && !up.newer, "stable only, same version → up to date");
        UpdateResult old = UpdateParser.parseReleases("[" + stable + "]", "3.3.0");
        check(old.ok && old.newer, "stable only, older current → update available");

        // Drafts and releases without an installable APK are ignored.
        UpdateResult skip = UpdateParser.parseReleases("[" + draft + "," + noApk + "," + beta + "," + stable + "]", "3.4.0");
        check(skip.ok && skip.newer, "draft/no-apk skipped");
        eq(skip.info.version, "3.5.0-beta.1", "draft 9.0.0 and asset-less 8.0.0 skipped");

        // API order is irrelevant: the largest applicable semver wins.
        UpdateResult unsorted = UpdateParser.parseReleases("[" + beta + "," + draft + "," + stable + "]", "3.3.0");
        check(unsorted.ok && unsorted.newer, "unsorted input");
        eq(unsorted.info.version, "3.5.0-beta.1", "max version chosen regardless of order");

        // Current is newer than everything published (dev build) → no update.
        UpdateResult ahead = UpdateParser.parseReleases("[" + stable + "," + beta + "]", "3.6.0");
        check(ahead.ok, "ahead parses");
        check(!ahead.newer, "3.6.0 is not offered 3.5.0-beta.1");

        // digest absent → fall back to the checksum table in the release body.
        String tableNotes = "notes\n\n### 校验\n\n| 文件 | 大小 | SHA256 |\n|---|---|---|\n| `DroidExtend.apk` | 2000 bytes | `" + HEX_A + "` |\n";
        String noDigest = release("v3.5.0-beta.2", "3.5.0-beta.2", true, false, "2026-12-22T00:00:00Z", tableNotes,
                asset("DroidExtend.apk", 2000, null, DL), "");
        UpdateResult fallback = UpdateParser.parseReleases("[" + noDigest + "]", "3.4.0");
        check(fallback.ok && fallback.newer, "digest-less release parses");
        eq(fallback.info.sha256, HEX_A, "sha256 falls back to notes table");
        eq(fallback.info.notes, tableNotes, "notes untouched by parsing");

        // API digest wins over the table; malformed digest falls back.
        String both = release("v3.5.0-beta.3", "3.5.0-beta.3", true, false, "2026-12-23T00:00:00Z", tableNotes,
                asset("DroidExtend.apk", 2000, "sha256:" + HEX_B, DL), "");
        UpdateResult bothR = UpdateParser.parseReleases("[" + both + "]", "3.4.0");
        eq(bothR.info.sha256, HEX_B, "API digest preferred over notes table");
        String badDigest = release("v3.5.0-beta.4", "3.5.0-beta.4", true, false, "2026-12-24T00:00:00Z", tableNotes,
                asset("DroidExtend.apk", 2000, "sha256:nothex", DL), "");
        UpdateResult badR = UpdateParser.parseReleases("[" + badDigest + "]", "3.4.0");
        eq(badR.info.sha256, HEX_A, "invalid digest ignored, notes table used");
        String neither = release("v3.5.0-beta.5", "3.5.0-beta.5", true, false, "2026-12-25T00:00:00Z", "plain notes",
                asset("DroidExtend.apk", 2000, null, DL), "");
        UpdateResult noneR = UpdateParser.parseReleases("[" + neither + "]", "3.4.0");
        check(noneR.ok, "release without any sha still parses");
        eq(noneR.info.sha256, "", "sha256 empty when nothing reliable is published");

        // Asset selection: exact default name preferred; non-apk and checksum files ignored.
        String assets = release("v3.5.0-beta.6", "3.5.0-beta.6", true, false, "2026-12-26T00:00:00Z", "n",
                asset("DroidExtend.apk.sha256", 64, null, "https://example.invalid/a.sha256") + ","
                        + asset("DroidExtend-3.5.0-beta.6.apk", 1500, "sha256:" + HEX_A, "https://example.invalid/versioned.apk") + ","
                        + asset("DroidExtend.apk", 2000, "sha256:" + HEX_B, DL) + ","
                        + asset("DroidExtend.apk.zip", 3000, null, "https://example.invalid/a.zip"), "");
        UpdateInfo pick = UpdateParser.parseReleases("[" + assets + "]", "3.4.0").info;
        eq(pick.apkName, "DroidExtend.apk", "exact DroidExtend.apk preferred");
        eq(pick.apkUrl, DL, "preferred asset url");
        String versionedOnly = release("v3.5.0-beta.7", "3.5.0-beta.7", true, false, "2026-12-26T00:00:00Z", "n",
                asset("DroidExtend.apk.sha256", 64, null, "https://example.invalid/a.sha256") + ","
                        + asset("droidextend-3.5.0-beta.7.APK", 1500, "sha256:" + HEX_A, "https://example.invalid/versioned.apk") + ","
                        + asset("DroidExtend.apk.zip", 3000, null, "https://example.invalid/a.zip"), "");
        UpdateInfo vpick = UpdateParser.parseReleases("[" + versionedOnly + "]", "3.4.0").info;
        eq(vpick.apkName, "droidextend-3.5.0-beta.7.APK", "versioned apk accepted case-insensitively");
        eq(vpick.apkSize, 1500L, "versioned apk size");
        check(UpdateParser.isApkAsset("DroidExtend.apk"), "isApkAsset default");
        check(UpdateParser.isApkAsset(" DroidExtend-9.APK "), "isApkAsset trims + case");
        check(!UpdateParser.isApkAsset("DroidExtend.apk.sha256"), "isApkAsset excludes sha256 sidecar");
        check(!UpdateParser.isApkAsset("DroidExtend-Setup.exe"), "isApkAsset excludes exe");
        check(!UpdateParser.isApkAsset("Other.apk"), "isApkAsset needs the DroidExtend prefix");
        check(!UpdateParser.isApkAsset(null), "isApkAsset null");

        // Release name/tag fallbacks and missing optional fields.
        String minimal = "{\"tag_name\":\"v3.5.0\",\"prerelease\":false,\"draft\":false,\"assets\":[{\"name\":\"DroidExtend.apk\",\"size\":123,\"browser_download_url\":\"https://github.com/Blank2007/DroidExtend/releases/download/v3.5.0/DroidExtend.apk\"}]}";
        UpdateResult min = UpdateParser.parseReleases("[" + minimal + "]", "3.4.0");
        check(min.ok && min.newer, "minimal release parses");
        eq(min.info.notes, "", "missing body → empty notes");
        eq(min.info.publishedAt, "", "missing published_at → empty");
        eq(min.info.sha256, "", "missing digest → empty sha");
        eq(min.info.htmlUrl, UpdateInfo.DEFAULT_RELEASES_PAGE, "missing html_url → default releases page");
        eq(min.info.prerelease, false, "missing prerelease flag false");
        check(min.info.apkSize == 123L, "size parsed from long");

        // Release with the prerelease API flag but a stable-looking version.
        String flagged = release("v3.6.0", "3.6.0", true, false, "2026-12-27T00:00:00Z", "n",
                asset("DroidExtend.apk", 10, null, DL), "");
        UpdateInfo f = UpdateParser.parseReleases("[" + flagged + "]", "3.4.0").info;
        eq(f.prerelease, true, "prerelease flag kept even for stable-looking tag");
        eq(f.version, "3.6.0", "version from tag when name differs");
        UpdateResult flaggedOff = UpdateParser.parseReleases("[" + stable + "," + flagged + "]", "3.4.0", false);
        check(flaggedOff.ok && !flaggedOff.newer, "API prerelease flag honoured with prereleases off");
        eq(flaggedOff.info.version, "3.4.0", "flagged release skipped when prereleases are off");
        UpdateResult flaggedOn = UpdateParser.parseReleases("[" + stable + "," + flagged + "]", "3.4.0", true);
        check(flaggedOn.ok && flaggedOn.newer, "API prerelease flag offered when prereleases are on");

        // Failure shapes never throw.
        UpdateResult bad = UpdateParser.parseReleases("{not json", "3.4.0");
        check(!bad.ok, "invalid json fails");
        check(bad.error != null && !bad.error.isEmpty(), "invalid json has readable error");
        check(bad.info == null, "failure carries no info");
        UpdateResult empty = UpdateParser.parseReleases("[]", "3.4.0");
        check(!empty.ok && empty.error != null && !empty.error.isEmpty(), "empty array fails with message");
        UpdateResult object = UpdateParser.parseReleases("{\"message\":\"API rate limit exceeded\"}", "3.4.0");
        check(!object.ok, "error object fails");
        check(object.error != null && object.error.contains("API rate limit exceeded"), "API message surfaced");
        check(!UpdateParser.parseReleases(null, "3.4.0").ok, "null body fails");
        check(!UpdateParser.parseReleases("", "3.4.0").ok, "empty body fails");
        UpdateResult onlyDraft = UpdateParser.parseReleases("[" + draft + "]", "3.4.0");
        check(!onlyDraft.ok && onlyDraft.error != null && !onlyDraft.error.isEmpty(), "only draft releases → readable error");
        UpdateResult onlyNoApk = UpdateParser.parseReleases("[" + noApk + "]", "3.4.0");
        check(!onlyNoApk.ok && onlyNoApk.error != null && !onlyNoApk.error.isEmpty(), "no installable asset → readable error");
        UpdateResult notArray = UpdateParser.parseReleases("\"hello\"", "3.4.0");
        check(!notArray.ok, "non-array fails");
        UpdateResult badEntry = UpdateParser.parseReleases("[42,null," + stable + "]", "3.3.0");
        check(badEntry.ok && badEntry.newer, "non-object entries skipped");

        eq(UpdateParser.abbreviate("hello", 10), "hello", "abbreviate short");
        eq(UpdateParser.abbreviate("hello world", 8), "hello wo…", "abbreviate long");
        eq(UpdateParser.abbreviate(null, 8), "", "abbreviate null");
    }
}
