package com.droidextend;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

/**
 * DroidExtend touch channel authentication (ADR-011, 9-byte records).
 *
 * Pure Java on purpose: no Android imports, so android/test/TouchAuthTest.java
 * can exercise the exact wire bytes on a plain JVM (and in CI).
 *
 * Wire contract, frozen in stage 6 (tools/tmp/stage6-contract.md):
 *   record  = 9 bytes little-endian: action u8, x u16, y u16, z u32
 *   AUTH    = action 7; every other action (1..6) is an ordinary touch record
 *   host -> phone challenge : action=7 x=0xA001 y=1 z=nonce (u32 LE)
 *   phone -> host response  : 4 records action=7 x=0xA101+i y=1,
 *                             z = proof[i*4..i*4+4] (u32 LE)
 *   proof = HMAC-SHA256(secret, "DroidExtend touch auth v1" || nonce_le)[0..16]
 *
 * The host never sends anything else on this channel. A host that sends no
 * challenge within the client handshake timeout is an old host and the client
 * continues as a legacy client (no auth records at all).
 */
public final class TouchAuth {

    public static final int AUTH_ACTION = 7;
    public static final int CHALLENGE_X = 0xA001;
    public static final int RESPONSE_X_BASE = 0xA101;
    public static final int AUTH_VERSION = 1;
    public static final int PROOF_LEN = 16;
    public static final int RESPONSE_RECORDS = 4;
    public static final int RECORD_SIZE = 9;
    public static final int SECRET_LEN = 32;
    public static final int RESPONSE_BYTES = RESPONSE_RECORDS * RECORD_SIZE;

    private static final String HMAC = "HmacSHA256";
    private static final byte[] MSG_PREFIX =
            "DroidExtend touch auth v1".getBytes(StandardCharsets.US_ASCII);

    private TouchAuth() {
    }

    /** HMAC-SHA256(key, msg). */
    public static byte[] hmacSha256(byte[] key, byte[] msg) {
        try {
            Mac mac = Mac.getInstance(HMAC);
            mac.init(new SecretKeySpec(key, HMAC));
            return mac.doFinal(msg);
        } catch (Exception e) {
            throw new IllegalStateException("HmacSHA256 unavailable", e);
        }
    }

    public static int u16(byte[] b, int off) {
        return (b[off] & 0xFF) | ((b[off + 1] & 0xFF) << 8);
    }

    /** True when buf[off..off+9) is a stage-6 challenge record. */
    public static boolean isChallenge(byte[] buf, int off) {
        if (buf == null || off < 0 || off + RECORD_SIZE > buf.length) {
            return false;
        }
        return (buf[off] & 0xFF) == AUTH_ACTION && u16(buf, off + 1) == CHALLENGE_X;
    }

    /** Copy the 4 nonce bytes (already little-endian) out of a challenge. */
    public static byte[] nonceFromChallenge(byte[] buf, int off) {
        checkRecord(buf, off);
        return new byte[] {buf[off + 5], buf[off + 6], buf[off + 7], buf[off + 8]};
    }

    /** proof = HMAC-SHA256(secret, prefix || nonce4)[0..16]. */
    public static byte[] proof(byte[] secret, byte[] nonce4) {
        if (secret == null || secret.length == 0) {
            throw new IllegalArgumentException("secret required");
        }
        if (nonce4 == null || nonce4.length != 4) {
            throw new IllegalArgumentException("nonce must be 4 bytes");
        }
        byte[] msg = new byte[MSG_PREFIX.length + 4];
        System.arraycopy(MSG_PREFIX, 0, msg, 0, MSG_PREFIX.length);
        System.arraycopy(nonce4, 0, msg, MSG_PREFIX.length, 4);
        byte[] full = hmacSha256(secret, msg);
        byte[] out = new byte[PROOF_LEN];
        System.arraycopy(full, 0, out, 0, PROOF_LEN);
        return out;
    }

    /** The 4 response records (36 bytes) for one challenge nonce. */
    public static byte[] responseRecords(byte[] secret, byte[] nonce4) {
        byte[] p = proof(secret, nonce4);
        byte[] out = new byte[RESPONSE_BYTES];
        for (int i = 0; i < RESPONSE_RECORDS; i++) {
            int o = i * RECORD_SIZE;
            out[o] = (byte) AUTH_ACTION;
            putU16(out, o + 1, RESPONSE_X_BASE + i);
            putU16(out, o + 3, AUTH_VERSION);
            System.arraycopy(p, i * 4, out, o + 5, 4);
        }
        return out;
    }

    public static void putU16(byte[] b, int off, int v) {
        b[off] = (byte) (v & 0xFF);
        b[off + 1] = (byte) ((v >>> 8) & 0xFF);
    }

    private static void checkRecord(byte[] buf, int off) {
        if (buf == null || off < 0 || off + RECORD_SIZE > buf.length) {
            throw new IllegalArgumentException("short record");
        }
    }

    /**
     * Parse a user-entered 64-hex-character secret into 32 bytes.
     * Whitespace, ':' and '-' separators are tolerated. Returns null when the
     * text is not exactly 32 bytes of hex; callers treat null as not configured.
     */
    public static byte[] parseSecret(String text) {
        if (text == null) {
            return null;
        }
        StringBuilder clean = new StringBuilder(text.length());
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == ' ' || c == '\t' || c == '\r' || c == '\n'
                    || c == ':' || c == '-') {
                continue;
            }
            clean.append(c);
        }
        if (clean.length() != SECRET_LEN * 2) {
            return null;
        }
        byte[] out = new byte[SECRET_LEN];
        for (int i = 0; i < SECRET_LEN; i++) {
            int hi = hexDigit(clean.charAt(i * 2));
            int lo = hexDigit(clean.charAt(i * 2 + 1));
            if (hi < 0 || lo < 0) {
                return null;
            }
            out[i] = (byte) ((hi << 4) | lo);
        }
        return out;
    }

    /** Canonical lower-case 64 hex characters, for storing a parsed secret. */
    public static String formatSecret(byte[] secret) {
        return hex(secret);
    }

    private static int hexDigit(char c) {
        if (c >= '0' && c <= '9') return c - '0';
        if (c >= 'a' && c <= 'f') return c - 'a' + 10;
        if (c >= 'A' && c <= 'F') return c - 'A' + 10;
        return -1;
    }

    public static String hex(byte[] bytes) {
        if (bytes == null) {
            return "";
        }
        char[] digits = "0123456789abcdef".toCharArray();
        char[] out = new char[bytes.length * 2];
        for (int i = 0; i < bytes.length; i++) {
            int v = bytes[i] & 0xFF;
            out[i * 2] = digits[v >>> 4];
            out[i * 2 + 1] = digits[v & 0x0F];
        }
        return new String(out);
    }

    public static byte[] sha256(byte[] data) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(data);
        } catch (Exception e) {
            throw new IllegalStateException("SHA-256 unavailable", e);
        }
    }

    /**
     * Short, non-reversible label for a configured key: the first 8 hex
     * characters of SHA-256(secret). The settings sheet shows this so a user
     * can compare phone and host without either side revealing the key.
     */
    public static String fingerprint(byte[] secret) {
        if (secret == null || secret.length == 0) {
            return "";
        }
        return hex(sha256(secret)).substring(0, 8);
    }
}
