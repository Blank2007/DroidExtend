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
 *   - when both sides are prereleases with equal numbers, their tails compare
 *     identifier by identifier, semver style: 3.5.0-beta < 3.5.0-beta.1 <
 *     3.5.0-beta.2 < 3.5.0-beta.10 < 3.5.0-rc.1 < 3.5.0.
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

    private static boolean isNumeric(String s) {
        if (s.isEmpty()) {
            return false;
        }
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c < '0' || c > '9') {
                return false;
            }
        }
        return true;
    }

    private static String trimZeros(String s) {
        int i = 0;
        while (i < s.length() - 1 && s.charAt(i) == '0') {
            i++;
        }
        return s.substring(i);
    }

    /** Compare two prerelease tails identifier by identifier (semver style). */
    private static int comparePrerelease(String a, String b) {
        String[] left = a.split("\\.", -1);
        String[] right = b.split("\\.", -1);
        int n = Math.max(left.length, right.length);
        for (int i = 0; i < n; i++) {
            if (i >= left.length) {
                return -1;
            }
            if (i >= right.length) {
                return 1;
            }
            String x = left[i];
            String y = right[i];
            boolean xn = isNumeric(x);
            boolean yn = isNumeric(y);
            int c;
            if (xn && yn) {
                String xs = trimZeros(x);
                String ys = trimZeros(y);
                c = xs.length() != ys.length()
                        ? Integer.compare(xs.length(), ys.length())
                        : xs.compareTo(ys);
            } else if (xn) {
                c = -1;
            } else if (yn) {
                c = 1;
            } else {
                c = x.compareTo(y);
            }
            if (c != 0) {
                return c;
            }
        }
        return 0;
    }

    /**
     * Total ordering of two version strings: numeric key first, then the
     * prerelease tail (the text after the first '-'), semver style.
     */
    public static int compare(String a, String b) {
        int c = compareKeys(verKey(a), verKey(b));
        if (c != 0) {
            return c;
        }
        String sa = stripV(a);
        String sb = stripV(b);
        if (sa.equals(sb)) {
            return 0;
        }
        int da = sa.indexOf('-');
        int db = sb.indexOf('-');
        String ta = da < 0 ? "" : sa.substring(da + 1);
        String tb = db < 0 ? "" : sb.substring(db + 1);
        return comparePrerelease(ta, tb);
    }

    /** True when {@code latest} should be offered as an update over {@code current}. */
    public static boolean newer(String latest, String current) {
        if (latest == null || stripV(latest).isEmpty()) {
            return false;
        }
        return compare(latest, current == null ? "" : current) > 0;
    }
}
