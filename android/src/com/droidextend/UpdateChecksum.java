package com.droidextend;

import java.util.Locale;

/**
 * SHA-256 helpers for release metadata. Pure Java so the JVM tests can cover
 * them; the rules match the desktop updater (rust/dx-update):
 *
 *   digestSha(): GitHub's asset "digest" field, "sha256:<64 hex>", optional
 *                surrounding whitespace and any letter case;
 *   shaFromNotes(): fallback used when the API has no digest. The release body
 *                ends with the checksum table that `xtask release` appends:
 *                    | `DroidExtend.apk` | 162083 bytes | `<64 hex>` |
 *                We scan line by line; the first line mentioning the asset
 *                name wins, and inside it the first token made only of
 *                letters/digits/underscore that is exactly 64 hex characters.
 */
public final class UpdateChecksum {

    private UpdateChecksum() {
    }

    public static boolean isSha256Hex(String s) {
        if (s == null || s.length() != 64) {
            return false;
        }
        for (int i = 0; i < 64; i++) {
            char c = s.charAt(i);
            boolean hex = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
            if (!hex) {
                return false;
            }
        }
        return true;
    }

    /** Parse a GitHub asset "digest" value; returns lower-case hex or "". */
    public static String digestSha(String value) {
        if (value == null) {
            return "";
        }
        String s = value.trim().toLowerCase(Locale.ROOT);
        if (s.startsWith("sha256:")) {
            s = s.substring("sha256:".length());
        }
        return isSha256Hex(s) ? s : "";
    }

    /** Find the SHA-256 for {@code assetName} in the release notes; "" when absent. */
    public static String shaFromNotes(String notes, String assetName) {
        if (notes == null || assetName == null || assetName.isEmpty()) {
            return "";
        }
        String[] lines = notes.split("\\r?\\n", -1);
        for (String line : lines) {
            if (!line.contains(assetName)) {
                continue;
            }
            String token = firstSha256Token(line);
            if (!token.isEmpty()) {
                return token;
            }
        }
        return "";
    }

    /** First token (letters/digits/underscore runs) of exactly 64 hex chars, lower-cased. */
    private static String firstSha256Token(String line) {
        int n = line.length();
        int i = 0;
        while (i < n) {
            char c = line.charAt(i);
            if (!isTokenChar(c)) {
                i++;
                continue;
            }
            int start = i;
            while (i < n && isTokenChar(line.charAt(i))) {
                i++;
            }
            int len = i - start;
            if (len == 64) {
                String candidate = line.substring(start, i);
                if (isSha256Hex(candidate)) {
                    return candidate.toLowerCase(Locale.ROOT);
                }
            }
        }
        return "";
    }

    private static boolean isTokenChar(char c) {
        return Character.isLetterOrDigit(c) || c == '_';
    }
}
