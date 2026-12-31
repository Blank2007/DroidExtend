package com.droidextend;

import java.io.ByteArrayOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.Arrays;

/**
 * Wireless protocol v2 client crypto (DXv2).
 *
 * <p>Pure Java so the exact wire bytes can be exercised on a plain JVM, like
 * {@link TouchAuth}. The host side lives in {@code dx-protocol/src/secure.rs}
 * and {@code dx-core/src/crypto.rs}; labels, hash, key derivation and the
 * ChaCha20 stream match it byte for byte.
 *
 * <p>Video handshake (only when an auth token is configured, i.e. wireless):
 * <pre>
 *   phone -> host : "DXH2 &lt;hz&gt;\n"
 *                   "DXA2 &lt;cn, 16 random bytes as 32 lowercase hex&gt;\n"
 *   host -> phone : "DXC2 &lt;sn, 16 bytes as 32 lowercase hex&gt;\n"
 *   phone -> host : "DXP2 &lt;HMAC-SHA256(token, "DXv2 client proof" || cn || sn)&gt;\n"
 * </pre>
 * Everything the host sends after that (DXS3 header, note, frame lengths,
 * timestamps, payloads) is ChaCha20 ciphertext with the s2c stream; everything
 * the phone sends is ciphertext with the c2s stream.
 */
public final class SecureStream {

    public static final int TOKEN_LEN = 32;
    public static final int HANDSHAKE_NONCE_LEN = 16;
    public static final int CHACHA_NONCE_LEN = 12;
    /** Hard cap for one handshake line read byte-by-byte from the socket. */
    public static final int MAX_LINE_BYTES = 128;

    public static final String CLIENT_HELLO_MAGIC = "DXH2 ";
    public static final String CLIENT_NONCE_MAGIC = "DXA2 ";
    public static final String SERVER_NONCE_MAGIC = "DXC2 ";
    public static final String CLIENT_PROOF_MAGIC = "DXP2 ";

    private static final byte[] PROOF_LABEL = ascii("DXv2 client proof");
    private static final byte[] C2S_KEY_LABEL = ascii("DXv2 c2s key");
    private static final byte[] S2C_KEY_LABEL = ascii("DXv2 s2c key");
    private static final byte[] C2S_NONCE_LABEL = ascii("DXv2 c2s nonce");
    private static final byte[] S2C_NONCE_LABEL = ascii("DXv2 s2c nonce");
    private static final byte[] TOUCH_KEY_LABEL = ascii("DXv2 touch c2s key");
    private static final byte[] TOUCH_NONCE_LABEL = ascii("DXv2 touch c2s nonce");

    private static final SecureRandom RANDOM = new SecureRandom();

    private SecureStream() {
    }

    /** 16 random bytes from {@link SecureRandom}, for DXA2. */
    public static byte[] randomNonce() {
        byte[] out = new byte[HANDSHAKE_NONCE_LEN];
        RANDOM.nextBytes(out);
        return out;
    }

    /** "DXH2 &lt;hz&gt;\n": same hz value the old DXH1 hello carried. */
    public static String clientHelloLine(int hz) {
        return CLIENT_HELLO_MAGIC + hz + "\n";
    }

    /** "DXA2 &lt;32 lowercase hex&gt;\n". */
    public static String clientNonceLine(byte[] cn) {
        checkLen(cn, HANDSHAKE_NONCE_LEN, "client nonce");
        return CLIENT_NONCE_MAGIC + hex(cn) + "\n";
    }

    /**
     * Parses one "DXC2 &lt;32 lowercase hex&gt;" server nonce line (the
     * trailing newline is optional). Throws IllegalArgumentException for a
     * wrong magic, wrong length or anything but lowercase hex digits.
     */
    public static byte[] parseServerNonceLine(String line) {
        if (line == null) {
            throw new IllegalArgumentException("missing DXC2 server nonce line");
        }
        String s = line;
        if (s.endsWith("\n")) {
            s = s.substring(0, s.length() - 1);
        }
        if (s.endsWith("\r")) {
            s = s.substring(0, s.length() - 1);
        }
        if (!s.startsWith(SERVER_NONCE_MAGIC)) {
            throw new IllegalArgumentException("expected a DXC2 server nonce line");
        }
        String body = s.substring(SERVER_NONCE_MAGIC.length());
        byte[] sn = parseLowerHex(body, HANDSHAKE_NONCE_LEN);
        if (sn == null) {
            throw new IllegalArgumentException("DXC2 server nonce must be "
                    + (HANDSHAKE_NONCE_LEN * 2) + " lowercase hex characters");
        }
        return sn;
    }

    /**
     * Reads one line from {@code in} one byte at a time, stopping at '\n'
     * (never reading past it). Returns the line without the terminator.
     * Lines longer than {@code maxBytes} and EOF in the middle of a line
     * throw IOException; a clean EOF before the first byte throws EOFException.
     */
    public static String readLine(InputStream in, int maxBytes) throws IOException {
        if (in == null) {
            throw new NullPointerException("in");
        }
        ByteArrayOutputStream buf = new ByteArrayOutputStream(64);
        while (true) {
            int b = in.read();
            if (b < 0) {
                if (buf.size() == 0) {
                    throw new EOFException("connection closed before a handshake line was read");
                }
                throw new IOException("connection closed mid-line after " + buf.size() + " byte(s)");
            }
            if (b == '\n') {
                byte[] raw = buf.toByteArray();
                int len = raw.length;
                if (len > 0 && raw[len - 1] == '\r') {
                    len--;
                }
                return new String(raw, 0, len, StandardCharsets.ISO_8859_1);
            }
            if (buf.size() >= maxBytes) {
                throw new IOException("handshake line too long (> " + maxBytes + " bytes)");
            }
            buf.write(b);
        }
    }

    /**
     * proof = HMAC-SHA256(token, "DXv2 client proof" || cn || sn).
     */
    public static byte[] clientProof(byte[] token, byte[] cn, byte[] sn) {
        checkLen(token, TOKEN_LEN, "token");
        checkLen(cn, HANDSHAKE_NONCE_LEN, "client nonce");
        checkLen(sn, HANDSHAKE_NONCE_LEN, "server nonce");
        byte[] msg = new byte[PROOF_LABEL.length + cn.length + sn.length];
        int p = 0;
        System.arraycopy(PROOF_LABEL, 0, msg, p, PROOF_LABEL.length);
        p += PROOF_LABEL.length;
        System.arraycopy(cn, 0, msg, p, cn.length);
        p += cn.length;
        System.arraycopy(sn, 0, msg, p, sn.length);
        return TouchAuth.hmacSha256(token, msg);
    }

    /** "DXP2 &lt;64 lowercase hex&gt;\n". */
    public static String clientProofLine(byte[] token, byte[] cn, byte[] sn) {
        return CLIENT_PROOF_MAGIC + hex(clientProof(token, cn, sn)) + "\n";
    }

    /**
     * Derives both directions from the handshake nonces:
     * c2s_key = HMAC(token, "DXv2 c2s key" || cn || sn), s2c_key likewise,
     * and the first 12 bytes of the matching "c2s nonce" / "s2c nonce" HMACs
     * as the ChaCha20 nonces. Counter starts at 0 for both streams.
     */
    public static Session session(byte[] token, byte[] cn, byte[] sn) {
        checkLen(token, TOKEN_LEN, "token");
        checkLen(cn, HANDSHAKE_NONCE_LEN, "client nonce");
        checkLen(sn, HANDSHAKE_NONCE_LEN, "server nonce");
        byte[] context = new byte[cn.length + sn.length];
        System.arraycopy(cn, 0, context, 0, cn.length);
        System.arraycopy(sn, 0, context, cn.length, sn.length);
        byte[] c2sKey = deriveKey(token, C2S_KEY_LABEL, context);
        byte[] s2cKey = deriveKey(token, S2C_KEY_LABEL, context);
        byte[] c2sNonce = Arrays.copyOf(deriveKey(token, C2S_NONCE_LABEL, context),
                CHACHA_NONCE_LEN);
        byte[] s2cNonce = Arrays.copyOf(deriveKey(token, S2C_NONCE_LABEL, context),
                CHACHA_NONCE_LEN);
        return new Session(c2sKey, s2cKey, c2sNonce, s2cNonce);
    }

    /**
     * Touch channel cipher after the challenge/response exchange:
     * key = HMAC(secret, "DXv2 touch c2s key" || nonce4),
     * nonce = HMAC(secret, "DXv2 touch c2s nonce" || nonce4)[0..12].
     * nonce4 is the raw 4 nonce bytes already little-endian in the challenge
     * record (TouchAuth.nonceFromChallenge), identical to Rust's
     * {@code challenge_nonce.to_le_bytes()}.
     */
    public static ChaCha20 touchCipher(byte[] secret, byte[] nonce4) {
        if (secret == null || secret.length == 0) {
            throw new IllegalArgumentException("secret required");
        }
        if (nonce4 == null || nonce4.length != 4) {
            throw new IllegalArgumentException("nonce must be 4 bytes");
        }
        byte[] key = deriveKey(secret, TOUCH_KEY_LABEL, nonce4);
        byte[] derived = deriveKey(secret, TOUCH_NONCE_LABEL, nonce4);
        byte[] nonce = Arrays.copyOf(derived, CHACHA_NONCE_LEN);
        return new ChaCha20(key, nonce);
    }

    /**
     * Encodes {@code line + "\n"} as UTF-8 and encrypts it in place with the
     * given cipher. The cipher is stateful: successive calls continue the
     * same keystream, so callers must serialize calls on one direction.
     */
    public static byte[] encryptLine(ChaCha20 cipher, String line) {
        if (cipher == null) {
            throw new NullPointerException("cipher");
        }
        byte[] bytes = (line + "\n").getBytes(StandardCharsets.UTF_8);
        cipher.apply(bytes, 0, bytes.length);
        return bytes;
    }

    /** Lowercase hex, two characters per byte. */
    public static String hex(byte[] bytes) {
        return TouchAuth.hex(bytes);
    }

    /**
     * Strict lowercase-hex parser for an exact byte count; returns null when
     * the text has the wrong length or contains anything but 0-9 / a-f.
     */
    public static byte[] parseLowerHex(String text, int expectedBytes) {
        if (text == null || expectedBytes < 0 || text.length() != expectedBytes * 2) {
            return null;
        }
        byte[] out = new byte[expectedBytes];
        for (int i = 0; i < expectedBytes; i++) {
            int hi = lowerHexDigit(text.charAt(i * 2));
            int lo = lowerHexDigit(text.charAt(i * 2 + 1));
            if (hi < 0 || lo < 0) {
                return null;
            }
            out[i] = (byte) ((hi << 4) | lo);
        }
        return out;
    }

    /** HMAC-SHA256(key, label || context). */
    static byte[] deriveKey(byte[] key, byte[] label, byte[] context) {
        byte[] msg = new byte[label.length + context.length];
        System.arraycopy(label, 0, msg, 0, label.length);
        System.arraycopy(context, 0, msg, label.length, context.length);
        return TouchAuth.hmacSha256(key, msg);
    }

    private static int lowerHexDigit(char c) {
        if (c >= '0' && c <= '9') {
            return c - '0';
        }
        if (c >= 'a' && c <= 'f') {
            return c - 'a' + 10;
        }
        return -1;
    }

    private static void checkLen(byte[] value, int expected, String name) {
        if (value == null || value.length != expected) {
            throw new IllegalArgumentException(name + " must be " + expected + " bytes");
        }
    }

    private static byte[] ascii(String s) {
        return s.getBytes(StandardCharsets.US_ASCII);
    }

    /**
     * Derived key material and both ChaCha20 directions for one connection.
     * {@code outgoing} encrypts phone -> PC bytes (c2s); {@code incoming}
     * decrypts PC -> phone bytes (s2c). Each cipher is single-threaded.
     */
    public static final class Session {
        /** c2s: encrypt uplink bytes before writing them to the socket. */
        public final ChaCha20 outgoing;
        /** s2c: decrypt downlink bytes read from the socket. */
        public final ChaCha20 incoming;

        final byte[] c2sKey;
        final byte[] s2cKey;
        final byte[] c2sNonce;
        final byte[] s2cNonce;

        Session(byte[] c2sKey, byte[] s2cKey, byte[] c2sNonce, byte[] s2cNonce) {
            this.c2sKey = c2sKey;
            this.s2cKey = s2cKey;
            this.c2sNonce = c2sNonce;
            this.s2cNonce = s2cNonce;
            this.outgoing = new ChaCha20(c2sKey, c2sNonce);
            this.incoming = new ChaCha20(s2cKey, s2cNonce);
        }
    }
}
