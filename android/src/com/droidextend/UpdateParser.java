package com.droidextend;

import java.util.Locale;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Turns the GitHub "list releases" JSON into an {@link UpdateResult}.
 *
 * Why the list endpoint: every DroidExtend release is published as a GitHub
 * prerelease, and /releases/latest only ever points at the last stable one.
 * The list endpoint (newest first) includes prereleases; drafts are skipped
 * here even if a token ever makes them visible.
 *
 * Pure Java apart from org.json. On Android that comes from the platform; on
 * the build JVM the test classpath adds json-20240303.jar.
 */
public final class UpdateParser {

    private UpdateParser() {
    }

    /**
     * Pick the highest non-draft release that ships an APK asset and compare
     * it with {@code currentVersion} (the running versionName), prereleases
     * included.
     */
    public static UpdateResult parseReleases(String json, String currentVersion) {
        return parseReleases(json, currentVersion, true);
    }

    /**
     * Like {@link #parseReleases(String, String)}, but {@code includePrereleases}
     * decides whether beta releases take part. With it off, a list that only
     * holds prereleases means "nothing to offer" (ok, not newer, no info)
     * instead of a failure.
     */
    public static UpdateResult parseReleases(String json, String currentVersion,
            boolean includePrereleases) {
        if (json == null || json.trim().isEmpty()) {
            return UpdateResult.failure(Lang.t(
                    "更新服务器返回了空响应，请稍后重试。",
                    "The update server returned an empty response. Please try again."));
        }
        String trimmed = json.trim();
        if (trimmed.startsWith("{")) {
            // GitHub reports rate limits and other failures as an object.
            String detail = "";
            try {
                JSONObject obj = new JSONObject(trimmed);
                detail = optStr(obj, "message");
                if (detail.isEmpty()) {
                    detail = optStr(obj, "error");
                }
            } catch (JSONException ignored) {
                // Not JSON after all; fall through to the generic message below.
            }
            if (detail.isEmpty()) {
                detail = abbreviate(trimmed, 160);
            }
            return UpdateResult.failure(Lang.t("GitHub 返回错误：", "GitHub returned an error: ")
                    + abbreviate(detail, 240));
        }
        JSONArray releases;
        try {
            releases = new JSONArray(trimmed);
        } catch (JSONException e) {
            return UpdateResult.failure(Lang.t(
                    "更新信息解析失败：服务器返回的数据格式不正确。",
                    "Couldn't read the update information: the server returned an unexpected format."));
        }
        UpdateInfo best = null;
        long[] bestKey = null;
        boolean skippedPrerelease = false;
        for (int i = 0; i < releases.length(); i++) {
            JSONObject release = releases.optJSONObject(i);
            if (release == null) {
                continue;
            }
            UpdateInfo info = fromRelease(release);
            if (info == null) {
                continue;
            }
            if (!includePrereleases && info.prerelease) {
                skippedPrerelease = true;
                continue;
            }
            long[] key = UpdateSemver.verKey(info.version);
            if (best == null || UpdateSemver.compareKeys(key, bestKey) > 0) {
                best = info;
                bestKey = key;
            }
        }
        if (best == null) {
            if (skippedPrerelease) {
                return UpdateResult.ok(false, null);
            }
            return UpdateResult.failure(Lang.t(
                    "没有找到可用的安卓安装包（发布中没有 DroidExtend*.apk）。",
                    "No Android package is available: the releases don't contain a DroidExtend*.apk asset."));
        }
        boolean newer = UpdateSemver.newer(best.version, currentVersion == null ? "" : currentVersion);
        return UpdateResult.ok(newer, best);
    }

    /**
     * Build an UpdateInfo from one release object, or null when it is a draft
     * or has no usable APK asset (must be named DroidExtend*.apk, have a URL
     * and a positive size).
     */
    static UpdateInfo fromRelease(JSONObject release) {
        if (release == null) {
            return null;
        }
        if (release.optBoolean("draft", false)) {
            return null;
        }
        String tag = optStr(release, "tag_name");
        String title = optStr(release, "name");
        String version = UpdateSemver.stripV(tag.isEmpty() ? title : tag);
        if (version.isEmpty()) {
            return null;
        }
        String notes = optStr(release, "body");
        JSONArray assets = release.optJSONArray("assets");
        if (assets == null) {
            return null;
        }
        JSONObject exact = null;
        JSONObject other = null;
        for (int i = 0; i < assets.length(); i++) {
            JSONObject asset = assets.optJSONObject(i);
            if (asset == null) {
                continue;
            }
            String name = optStr(asset, "name");
            if (!isApkAsset(name)) {
                continue;
            }
            if (optStr(asset, "browser_download_url").isEmpty()) {
                continue;
            }
            if (asset.optLong("size", 0L) <= 0L) {
                continue;
            }
            if (name.equals("DroidExtend.apk")) {
                exact = asset;
                break;
            }
            if (other == null) {
                other = asset;
            }
        }
        JSONObject chosen = exact != null ? exact : other;
        if (chosen == null) {
            return null;
        }
        String assetName = optStr(chosen, "name");
        long size = chosen.optLong("size", 0L);
        String digest = optStr(chosen, "digest");
        String sha = UpdateChecksum.digestSha(digest);
        if (sha.isEmpty()) {
            // Older releases (or an API without digests): use the checksum
            // table xtask appends to the release body.
            sha = UpdateChecksum.shaFromNotes(notes, assetName);
        }
        String html = optStr(release, "html_url");
        if (html.isEmpty()) {
            html = UpdateInfo.DEFAULT_RELEASES_PAGE;
        }
        boolean prerelease = release.optBoolean("prerelease", false) || UpdateSemver.isPre(version);
        return new UpdateInfo(version, tag, notes, optStr(chosen, "browser_download_url"), size,
                sha, assetName, html, optStr(release, "published_at"), prerelease);
    }

    /** DroidExtend*.apk, case-insensitive; checksum files and other assets don't match. */
    public static boolean isApkAsset(String name) {
        if (name == null) {
            return false;
        }
        String n = name.trim().toLowerCase(Locale.ROOT);
        return n.startsWith("droidextend") && n.endsWith(".apk");
    }

    /** Shorten for an error line without cutting a surrogate pair. */
    public static String abbreviate(String s, int max) {
        if (s == null) {
            return "";
        }
        String oneLine = s.replace('\r', ' ').replace('\n', ' ').trim();
        if (oneLine.length() <= max) {
            return oneLine;
        }
        int end = max;
        if (end > 0 && Character.isHighSurrogate(oneLine.charAt(end - 1))) {
            end--;
        }
        return oneLine.substring(0, end) + "…";
    }

    /** org.json returns the string "null" for JSON null in some implementations; normalise that away. */
    private static String optStr(JSONObject o, String key) {
        Object v = o.opt(key);
        if (v == null || v == JSONObject.NULL) {
            return "";
        }
        return String.valueOf(v);
    }
}
