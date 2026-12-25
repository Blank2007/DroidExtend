package com.droidextend;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * Version ordering shared with the desktop updater (rust/dx-update).
 *
 * Rules, ported one-for-one so the phone and the PC never disagree about what
 * counts as newer:
 *   - a leading "v"/"V" and surrounding whitespace are ignored;
 *   - every run of ASCII digits is a numeric segment, missing ones are zero
 *     (so "2.4" == "2.4.0" == "v2.4");
 *   - a version containing alpha/beta/rc/pre/preview/dev is a prerelease and
 *     sorts before the stable release with the same first three numbers;
 *   - when both sides are prereleases with equal numbers, a different suffix
 *     string counts as newer (3.5.0-beta.2 > 3.5.0-beta).
 *
 * Pure Java (no Android imports) so it also runs on the build JVM.
 */
public final class UpdateSemver {

    private UpdateSemver() {
    }

    /** Trim and strip any leading v/V characters. */
    public static String stripV(String version) {
        if (version == null) {
            return "";
        }
        String s = version.trim();
        int i = 0;
        while (i < s.length() && (s.charAt(i) == 'v' || s.charAt(i) == 'V')) {
            i++;
        }
        return s.substring(i);
    }

    /** True when the version carries a prerelease marker. */
    public static boolean isPre(String version) {
        String s = stripV(version).toLowerCase(Locale.ROOT);
        return s.contains("alpha") || s.contains("beta") || s.contains("rc") || s.contains("pre")
                || s.contains("preview") || s.contains("dev");
    }

    /**
     * Sort key {major, minor, patch, stable}; stable is 1 for a stable version
     * and 0 for a prerelease. Mirrors dx-update's ver_key().
     */
    public static long[] verKey(String version) {
        String s = stripV(version);
        boolean pre = isPre(s);
        List<Long> numbers = new ArrayList<Long>();
        int i = 0;
        int n = s.length();
        while (i < n) {
            char c = s.charAt(i);
            if (c >= '0' && c <= '9') {
                long value = 0L;
                while (i < n) {
                    char d = s.charAt(i);
                    if (d < '0' || d > '9') {
                        break;
                    }
                    int digit = d - '0';
                    if (value > (Long.MAX_VALUE - digit) / 10L) {
                        value = Long.MAX_VALUE;
                    } else {
                        value = value * 10L + digit;
                    }
                    i++;
                }
                numbers.add(Long.valueOf(value));
            } else {
                i++;
            }
        }
        if (pre && numbers.size() > 3) {
            numbers = numbers.subList(0, 3);
        }
        while (numbers.size() < 3) {
            numbers.add(Long.valueOf(0L));
        }
        return new long[] {
                numbers.get(0).longValue(),
                numbers.get(1).longValue(),
                numbers.get(2).longValue(),
                pre ? 0L : 1L
        };
    }

    /** Lexicographic comparison of two verKey() results. */
    public static int compareKeys(long[] a, long[] b) {
        for (int i = 0; i < 4; i++) {
            if (a[i] < b[i]) {
                return -1;
            }
            if (a[i] > b[i]) {
                return 1;
            }
        }
        return 0;
    }

    /** True when {@code latest} should be offered as an update over {@code current}. */
    public static boolean newer(String latest, String current) {
        long[] a = verKey(latest);
        long[] b = verKey(current == null ? "" : current);
        int c = compareKeys(a, b);
        if (c != 0) {
            return c > 0;
        }
        String la = stripV(latest);
        String lb = stripV(current);
        return !la.isEmpty() && !la.equals(lb) && isPre(la) && isPre(lb);
    }
}
