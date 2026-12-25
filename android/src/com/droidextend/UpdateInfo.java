package com.droidextend;

/**
 * One installable Android release selected from the GitHub releases list.
 * Pure data; {@link UpdateParser} builds it from the API JSON.
 */
public final class UpdateInfo {

    /** Fallback release page when the API entry has no html_url. */
    public static final String DEFAULT_RELEASES_PAGE = "https://github.com/Blank2007/DroidExtend/releases";

    /** Version without the tag's leading "v", e.g. "3.5.0-beta.1". */
    public final String version;
    /** Raw tag_name from the API, e.g. "v3.5.0-beta.1". */
    public final String tag;
    /** Release body (Markdown, may be long). */
    public final String notes;
    /** Direct HTTPS URL of the APK asset (github.com, redirects to release-assets.githubusercontent.com). */
    public final String apkUrl;
    /** Asset size in bytes as reported by the API; the download must match exactly. */
    public final long apkSize;
    /** Lower-case hex SHA-256 from the API digest and/or the release notes; "" when unknown. */
    public final String sha256;
    /** Asset file name, e.g. "DroidExtend.apk". */
    public final String apkName;
    /** Human release page. */
    public final String htmlUrl;
    /** ISO-8601 publication time as returned by GitHub ("" when missing). */
    public final String publishedAt;
    /** True when GitHub flags the release as a prerelease or the version looks like one. */
    public final boolean prerelease;

    public UpdateInfo(String version, String tag, String notes, String apkUrl, long apkSize,
                      String sha256, String apkName, String htmlUrl, String publishedAt,
                      boolean prerelease) {
        this.version = version == null ? "" : version;
        this.tag = tag == null ? "" : tag;
        this.notes = notes == null ? "" : notes;
        this.apkUrl = apkUrl == null ? "" : apkUrl;
        this.apkSize = apkSize;
        this.sha256 = sha256 == null ? "" : sha256;
        this.apkName = apkName == null ? "" : apkName;
        this.htmlUrl = (htmlUrl == null || htmlUrl.isEmpty()) ? DEFAULT_RELEASES_PAGE : htmlUrl;
        this.publishedAt = publishedAt == null ? "" : publishedAt;
        this.prerelease = prerelease;
    }
}
