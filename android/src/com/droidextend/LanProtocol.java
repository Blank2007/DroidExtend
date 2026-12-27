package com.droidextend;

import java.io.ByteArrayOutputStream;
import java.net.InetAddress;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

/**
 * Pure-JVM half of the LAN direct link (protocol "lan1").
 *
 * <p>No Android classes are referenced here so that the whole thing can be exercised by the
 * desktop-side JVM tests in android/test. {@link LanClient} owns the sockets and the
 * SharedPreferences; this class owns the wire format, the pairing crypto and the pairing
 * state machine, and nothing here ever logs a code, nonce or token.</p>
 */
public final class LanProtocol {
    private LanProtocol() {}

    public static final String DX = "lan1";
    public static final int DEFAULT_LAN_PORT = 27185;
    public static final int DEFAULT_HOST_PORT = 27183;
    public static final int DEFAULT_TOUCH_PORT = 27184;
    public static final int DEFAULT_API_PORT = 27186;

    public static final String TYPE_ANNOUNCE = "announce";
    public static final String TYPE_ACK = "ack";
    /** PC -> phone unicast: asks this phone to show a pairing code for that PC. */
    public static final String TYPE_PAIR_BEGIN = "pair_begin";
    /** Phone -> PC: the new window's phone_nonce and its lifetime in seconds. */
    public static final String TYPE_PAIR_BEGIN_OK = "pair_begin_ok";
    /** Phone -> PC: this phone is already showing another PC's code. */
    public static final String TYPE_PAIR_BEGIN_FAIL = "pair_begin_fail";
    public static final String TYPE_PAIR_REQUEST = "pair_request";
    public static final String TYPE_PAIR_OK = "pair_ok";
    public static final String TYPE_PAIR_FAIL = "pair_fail";
    public static final String TYPE_FORGET_REQUEST = "forget_request";
    public static final String TYPE_FORGET_OK = "forget_ok";
    public static final String TYPE_CONNECT_REQUEST = "connect_req";

    public static final String REASON_CODE = "code";
    public static final String REASON_EXPIRED = "expired";
    public static final String REASON_LOCKED = "locked";
    public static final String REASON_BUSY = "busy";

    /** How long one pairing code stays valid. */
    public static final int PAIR_TTL_MS = 120_000;
    /** Wrong guesses allowed against one code before it is burned. */
    public static final int MAX_FAILURES = 5;
    public static final int TOKEN_BYTES = 32;
    public static final int NONCE_BYTES = 16;

    private static final String KDF_KEY = "DroidExtend LAN pair v1";
    private static final String KDF_INFO = "dx-lan1-kdf";
    private static final int KDF_ROUNDS = 4096;
    private static final String HMAC = "HmacSHA256";

    // ---------------------------------------------------------------- hex / bytes

    private static final char[] HEX_LOWER = "0123456789abcdef".toCharArray();

    public static String hex(byte[] data) {
        if (data == null) return "";
        char[] out = new char[data.length * 2];
        for (int i = 0; i < data.length; i++) {
            int v = data[i] & 0xFF;
            out[i * 2] = HEX_LOWER[v >>> 4];
            out[i * 2 + 1] = HEX_LOWER[v & 0x0F];
        }
        return new String(out);
    }

    /** Strict lowercase/uppercase hex decode; returns null when the text is not valid hex. */
    public static byte[] unhex(String text) {
        if (text == null) return null;
        String s = text.trim();
        if ((s.length() & 1) != 0) return null;
        byte[] out = new byte[s.length() / 2];
        for (int i = 0; i < out.length; i++) {
            int hi = Character.digit(s.charAt(i * 2), 16);
            int lo = Character.digit(s.charAt(i * 2 + 1), 16);
            if (hi < 0 || lo < 0) return null;
            out[i] = (byte) ((hi << 4) | lo);
        }
        return out;
    }

    /** Constant-time comparison; only the length may leak. */
    public static boolean constantTimeEquals(byte[] a, byte[] b) {
        if (a == null || b == null || a.length != b.length) return false;
        int diff = 0;
        for (int i = 0; i < a.length; i++) diff |= a[i] ^ b[i];
        return diff == 0;
    }

    static void wipe(byte[] data) {
        if (data != null) Arrays.fill(data, (byte) 0);
    }

    public static byte[] sha256(byte[] data) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(data);
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    public static byte[] hmacSha256(byte[] key, byte[] message) {
        // Hand Mac a private copy: some JDK providers clear the key material they were given
        // when the Mac is released, and callers must be able to reuse an intermediate K.
        byte[] keyCopy = key.clone();
        try {
            Mac mac = Mac.getInstance(HMAC);
            mac.init(new SecretKeySpec(keyCopy, HMAC));
            return mac.doFinal(message);
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        } finally {
            wipe(keyCopy);
        }
    }

    private static byte[] ascii(String s) {
        return s.getBytes(StandardCharsets.US_ASCII);
    }

    private static byte[] concat(byte[]... parts) {
        int n = 0;
        for (byte[] p : parts) n += p.length;
        byte[] out = new byte[n];
        int off = 0;
        for (byte[] p : parts) {
            System.arraycopy(p, 0, out, off, p.length);
            off += p.length;
        }
        return out;
    }

    // ---------------------------------------------------------------- pairing crypto

    /** Runs HMAC-SHA256(prev, "dx-lan1-kdf") 4096 times over the initial digest. */
    static byte[] stretch(byte[] k0) {
        byte[] k = k0.clone();
        byte[] info = ascii(KDF_INFO);
        for (int i = 0; i < KDF_ROUNDS; i++) k = hmacSha256(k, info);
        return k;
    }

    /** K = repeated-HMAC(stretch) over the 6-digit code and the two 16-byte nonces. */
    public static byte[] deriveKey(String code, byte[] phoneNonce, byte[] pcNonce) {
        byte[] msg = concat(ascii(code + "|"), phoneNonce, pcNonce);
        byte[] k0 = hmacSha256(ascii(KDF_KEY), msg);
        try {
            return stretch(k0);
        } finally {
            wipe(k0);
        }
    }

    /** The value the phone sends in pair_request proof and checks in pair_ok proof. */
    public static byte[] requestProof(byte[] k, String pcId, byte[] pcNonce, byte[] phoneNonce) {
        return hmacSha256(k, ascii("dx-lan1 proof|" + pcId + "|" + hex(pcNonce)));
    }

    /** The value the PC returns in pair_ok proof. */
    public static byte[] okProof(byte[] k, String pcId, byte[] pcNonce, byte[] phoneNonce) {
        return hmacSha256(k, ascii("dx-lan1 ok|" + pcId + "|" + hex(pcNonce) + "|" + hex(phoneNonce)));
    }

    static byte[] tokenKeystream(byte[] k, byte[] pcNonce, byte[] phoneNonce) {
        return hmacSha256(k, ascii("dx-lan1 token|" + hex(pcNonce) + "|" + hex(phoneNonce)));
    }

    /** XORs the sealed token with the keystream. The same call seals and opens. */
    static byte[] xorSeal(byte[] k, byte[] pcNonce, byte[] phoneNonce, byte[] sealed) {
        byte[] stream = tokenKeystream(k, pcNonce, phoneNonce);
        byte[] out = new byte[sealed.length];
        for (int i = 0; i < out.length; i++) out[i] = (byte) (sealed[i] ^ stream[i % stream.length]);
        return out;
    }

    public static byte[] forgetProof(byte[] token, String nonceHex) {
        return hmacSha256(token, ascii("dx-lan1 forget|" + nonceHex));
    }

    public static String randomHex(SecureRandom rng, int bytes) {
        byte[] b = new byte[bytes];
        rng.nextBytes(b);
        return hex(b);
    }

    // ---------------------------------------------------------------- tiny JSON

    private static void appendJsonString(StringBuilder out, String s) {
        out.append('"');
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"': out.append("\\\""); break;
                case '\\': out.append("\\\\"); break;
                case '\n': out.append("\\n"); break;
                case '\r': out.append("\\r"); break;
                case '\t': out.append("\\t"); break;
                default:
                    if (c < 0x20) out.append(String.format(Locale.US, "\\u%04x", (int) c));
                    else out.append(c);
            }
        }
        out.append('"');
    }

    private static Map<String, Object> parseObject(String text) {
        if (text == null) return null;
        Parser p = new Parser(text.trim());
        try {
            Object v = p.value();
            p.ws();
            if (!(v instanceof Map) || p.pos != p.s.length()) return null;
            @SuppressWarnings("unchecked")
            Map<String, Object> map = (Map<String, Object>) v;
            return map;
        } catch (RuntimeException e) {
            return null;
        }
    }

    /** A deliberately small JSON reader: objects, arrays, strings, integers, booleans, null. */
    private static final class Parser {
        final String s;
        int pos;
        int depth;

        Parser(String s) {
            this.s = s;
        }

        void ws() {
            while (pos < s.length()) {
                char c = s.charAt(pos);
                if (c == ' ' || c == '\t' || c == '\r' || c == '\n') pos++;
                else break;
            }
        }

        Object value() {
            ws();
            if (pos >= s.length()) throw new IllegalArgumentException();
            char c = s.charAt(pos);
            if (c == '{') return object();
            if (c == '[') return array();
            if (c == '"') return string();
            if (c == 't' && s.startsWith("true", pos)) { pos += 4; return Boolean.TRUE; }
            if (c == 'f' && s.startsWith("false", pos)) { pos += 5; return Boolean.FALSE; }
            if (c == 'n' && s.startsWith("null", pos)) { pos += 4; return null; }
            if (c == '-' || (c >= '0' && c <= '9')) return number();
            throw new IllegalArgumentException();
        }

        private Map<String, Object> object() {
            if (++depth > 16) throw new IllegalArgumentException();
            Map<String, Object> map = new LinkedHashMap<>();
            pos++;
            ws();
            if (pos < s.length() && s.charAt(pos) == '}') { pos++; depth--; return map; }
            while (true) {
                ws();
                if (pos >= s.length() || s.charAt(pos) != '"') throw new IllegalArgumentException();
                String key = string();
                ws();
                if (pos >= s.length() || s.charAt(pos) != ':') throw new IllegalArgumentException();
                pos++;
                map.put(key, value());
                ws();
                if (pos >= s.length()) throw new IllegalArgumentException();
                char c = s.charAt(pos++);
                if (c == '}') break;
                if (c != ',') throw new IllegalArgumentException();
            }
            depth--;
            return map;
        }

        private List<Object> array() {
            if (++depth > 16) throw new IllegalArgumentException();
            List<Object> list = new ArrayList<>();
            pos++;
            ws();
            if (pos < s.length() && s.charAt(pos) == ']') { pos++; depth--; return list; }
            while (true) {
                list.add(value());
                ws();
                if (pos >= s.length()) throw new IllegalArgumentException();
                char c = s.charAt(pos++);
                if (c == ']') break;
                if (c != ',') throw new IllegalArgumentException();
            }
            depth--;
            return list;
        }

        private String string() {
            pos++;
            StringBuilder sb = new StringBuilder();
            while (pos < s.length()) {
                char c = s.charAt(pos++);
                if (c == '"') return sb.toString();
                if (c != '\\') { sb.append(c); continue; }
                if (pos >= s.length()) throw new IllegalArgumentException();
                char e = s.charAt(pos++);
                switch (e) {
                    case '"': sb.append('"'); break;
                    case '\\': sb.append('\\'); break;
                    case '/': sb.append('/'); break;
                    case 'b': sb.append('\b'); break;
                    case 'f': sb.append('\f'); break;
                    case 'n': sb.append('\n'); break;
                    case 'r': sb.append('\r'); break;
                    case 't': sb.append('\t'); break;
                    case 'u':
                        if (pos + 4 > s.length()) throw new IllegalArgumentException();
                        sb.append((char) Integer.parseInt(s.substring(pos, pos + 4), 16));
                        pos += 4;
                        break;
                    default: throw new IllegalArgumentException();
                }
            }
            throw new IllegalArgumentException();
        }

        private Object number() {
            int start = pos;
            if (s.charAt(pos) == '-') pos++;
            int digits = pos;
            while (pos < s.length() && s.charAt(pos) >= '0' && s.charAt(pos) <= '9') pos++;
            if (pos == digits) throw new IllegalArgumentException();
            if (pos < s.length() && (s.charAt(pos) == '.' || s.charAt(pos) == 'e' || s.charAt(pos) == 'E')) {
                // Fractions/exponents are not part of lan1; skip them so the object still parses.
                pos++;
                while (pos < s.length() && "+-.eE0123456789".indexOf(s.charAt(pos)) >= 0) pos++;
                return Double.valueOf(s.substring(start, pos));
            }
            if (pos - start > 18) throw new IllegalArgumentException();
            return Long.valueOf(s.substring(start, pos));
        }
    }

    // ---------------------------------------------------------------- message model

    /** One parsed lan1 datagram. Unknown types parse too; callers switch on {@link #type}. */
    public static final class Message {
        public String type = "";
        public String id = "";
        /** PC identity on connect_req (falls back to {@link #id}). */
        public String pcId = "";
        public String name = "";
        public String ver = "";
        public String reason = "";
        public String host = "";
        public int port = -1;
        public long boot = -1;
        /** pc_nonce for pair_* / forget_request, phone_nonce for pair_*; lower-case hex. */
        public String pcNonce = "";
        public String phoneNonce = "";
        public String nonce = "";
        public String proof = "";
        public String sealed = "";
        public String token = "";
        public int lanPort = DEFAULT_LAN_PORT;
        public int hostPort = DEFAULT_HOST_PORT;
        public int touchPort = DEFAULT_TOUCH_PORT;
        public boolean hasLanPort;
        public boolean hasHostPort;
        public boolean hasTouchPort;
        /** Lifetime announced by pair_begin_ok, in seconds; -1 when absent. */
        public int ttl = -1;

        public byte[] nonceBytes() { return unhex(pcNonce); }
        public byte[] phoneNonceBytes() { return unhex(phoneNonce); }
        public byte[] forgetNonceBytes() { return unhex(nonce); }
        public byte[] proofBytes() { return unhex(proof); }
        public byte[] sealedBytes() { return unhex(sealed); }
    }

    private static String str(Map<String, Object> m, String key) {
        Object v = m.get(key);
        return v instanceof String ? (String) v : "";
    }

    private static int portOf(Map<String, Object> m, String key, int fallback, boolean[] present) {
        Object v = m.get(key);
        if (v instanceof Number) {
            long n = ((Number) v).longValue();
            if (n >= 1 && n <= 65535) {
                if (present != null) present[0] = true;
                return (int) n;
            }
        }
        return fallback;
    }

    /** Parses one datagram; returns null for anything that is not a lan1 object. */
    public static Message parse(String text) {
        Map<String, Object> m = parseObject(text);
        if (m == null) return null;
        if (!DX.equals(str(m, "dx"))) return null;
        String type = str(m, "type");
        if (type.isEmpty()) return null;
        Message msg = new Message();
        msg.type = type;
        msg.id = str(m, "id");
        msg.pcId = str(m, "pc_id");
        if (msg.pcId.isEmpty()) msg.pcId = msg.id;
        msg.name = str(m, "name");
        msg.ver = str(m, "ver");
        msg.reason = str(m, "reason");
        msg.host = str(m, "host");
        Object p = m.get("port");
        if (p instanceof Number) {
            long n = ((Number) p).longValue();
            if (n >= 1 && n <= 65535) msg.port = (int) n;
        }
        Object b = m.get("boot");
        if (b instanceof Number) msg.boot = ((Number) b).longValue();
        msg.pcNonce = str(m, "pc_nonce");
        msg.phoneNonce = str(m, "phone_nonce");
        msg.nonce = str(m, "nonce");
        msg.proof = str(m, "proof");
        msg.sealed = str(m, "sealed");
        msg.token = str(m, "token");
        Object ttl = m.get("ttl");
        if (ttl instanceof Number) {
            long n = ((Number) ttl).longValue();
            if (n >= 0 && n <= Integer.MAX_VALUE) msg.ttl = (int) n;
        }
        boolean[] present = new boolean[1];
        msg.lanPort = portOf(m, "lan_port", DEFAULT_LAN_PORT, present);
        msg.hasLanPort = present[0];
        present[0] = false;
        msg.hostPort = portOf(m, "host_port", DEFAULT_HOST_PORT, present);
        msg.hasHostPort = present[0];
        present[0] = false;
        msg.touchPort = portOf(m, "touch_port", DEFAULT_TOUCH_PORT, present);
        msg.hasTouchPort = present[0];
        return msg;
    }

    /**
     * Builds the phone's announce beacon. Pairing no longer leaks into discovery:
     * the PC asks for a code explicitly with {@code pair_begin}.
     */
    public static String buildAnnounce(String id, String name, String ver, int port) {
        StringBuilder sb = new StringBuilder(256);
        sb.append("{\"dx\":\"").append(DX).append("\",\"type\":\"announce\",\"id\":");
        appendJsonString(sb, id == null ? "" : id);
        sb.append(",\"name\":");
        appendJsonString(sb, name == null ? "" : name);
        sb.append(",\"ver\":");
        appendJsonString(sb, ver == null ? "" : ver);
        sb.append(",\"port\":").append(port);
        sb.append('}');
        return sb.toString();
    }

    /** Phone's reply to the PC that just opened a pairing window. */
    public static String buildPairBeginOk(String pcId, String phoneNonceHex, int ttlSeconds) {
        StringBuilder sb = new StringBuilder(192);
        sb.append("{\"dx\":\"").append(DX).append("\",\"type\":\"").append(TYPE_PAIR_BEGIN_OK).append("\",\"id\":");
        appendJsonString(sb, pcId == null ? "" : pcId);
        sb.append(",\"nonce\":\"").append(phoneNonceHex == null ? "" : phoneNonceHex)
                .append("\",\"ttl\":").append(ttlSeconds).append('}');
        return sb.toString();
    }

    /** Phone's refusal: another PC already owns the code currently on screen. */
    public static String buildPairBeginFail(String pcId, String reason) {
        StringBuilder sb = new StringBuilder(160);
        sb.append("{\"dx\":\"").append(DX).append("\",\"type\":\"").append(TYPE_PAIR_BEGIN_FAIL).append("\",\"id\":");
        appendJsonString(sb, pcId == null ? "" : pcId);
        sb.append(",\"reason\":");
        appendJsonString(sb, reason == null ? "" : reason);
        sb.append('}');
        return sb.toString();
    }

    public static String buildPairOk(String id, String name, String pcNonceHex, String phoneNonceHex, byte[] proof) {
        StringBuilder sb = new StringBuilder(256);
        sb.append("{\"dx\":\"").append(DX).append("\",\"type\":\"pair_ok\",\"id\":");
        appendJsonString(sb, id == null ? "" : id);
        sb.append(",\"name\":");
        appendJsonString(sb, name == null ? "" : name);
        sb.append(",\"pc_nonce\":\"").append(pcNonceHex).append("\",\"phone_nonce\":\"").append(phoneNonceHex)
                .append("\",\"proof\":\"").append(hex(proof)).append("\"}");
        return sb.toString();
    }

    public static String buildPairFail(String id, String pcNonceHex, String phoneNonceHex, String reason) {
        StringBuilder sb = new StringBuilder(192);
        sb.append("{\"dx\":\"").append(DX).append("\",\"type\":\"pair_fail\",\"id\":");
        appendJsonString(sb, id == null ? "" : id);
        sb.append(",\"reason\":\"").append(reason).append('"');
        if (pcNonceHex != null && !pcNonceHex.isEmpty()) sb.append(",\"pc_nonce\":\"").append(pcNonceHex).append('"');
        if (phoneNonceHex != null && !phoneNonceHex.isEmpty()) sb.append(",\"phone_nonce\":\"").append(phoneNonceHex).append('"');
        sb.append('}');
        return sb.toString();
    }

    public static String buildForgetOk(String id, String nonceHex) {
        StringBuilder sb = new StringBuilder(160);
        sb.append("{\"dx\":\"").append(DX).append("\",\"type\":\"forget_ok\",\"id\":");
        appendJsonString(sb, id == null ? "" : id);
        sb.append(",\"nonce\":\"").append(nonceHex == null ? "" : nonceHex).append("\"}");
        return sb.toString();
    }

    /** forget_request's proof is HMAC(token, "dx-lan1 forget|" + nonce). */
    public static boolean verifyForget(byte[] token, String nonceHex, byte[] proof) {
        if (token == null || token.length != TOKEN_BYTES) return false;
        if (nonceHex == null || nonceHex.isEmpty() || proof == null || proof.length != 32) return false;
        return constantTimeEquals(forgetProof(token, nonceHex), proof);
    }

    // ---------------------------------------------------------------- pairing code state machine

    /** Immutable clock so the state machine can be tested without sleeping. */
    public interface Clock {
        long now();
    }

    /** One reply produced by {@link PairingSession}: either pair_ok or pair_fail. */
    public static final class PairOutcome {
        public final boolean ok;
        public final String reason;
        public final String pcNonce;
        public final String phoneNonce;
        public final String replyJson;
        /** Token bytes after a successful pairing; null otherwise. Caller owns and should wipe. */
        public final byte[] token;
        public final String pcId;

        PairOutcome(boolean ok, String reason, String pcNonce, String phoneNonce, String replyJson, byte[] token, String pcId) {
            this.ok = ok;
            this.reason = reason;
            this.pcNonce = pcNonce;
            this.phoneNonce = phoneNonce;
            this.replyJson = replyJson;
            this.token = token;
            this.pcId = pcId;
        }
    }

    /**
     * Holds the current 6-digit code, its nonce and the failure counter. Not thread-safe by
     * itself: {@link LanClient} calls it under its pairing lock (the methods are synchronized
     * on the session anyway).
     */
    public static final class PairingSession {
        private final Clock clock;
        private final SecureRandom rng;
        private final String deviceId;
        private final String deviceName;

        private boolean active;
        private String code;
        private byte[] nonce;
        private byte[] lastNonce;
        private String pcId;
        private String pcName;
        /** True once the last window was burned by five wrong guesses (answers "locked"). */
        private boolean burned;
        private int failures;
        private long startedAt;
        public PairingSession(String deviceId, String deviceName, Clock clock, SecureRandom rng) {
            this.deviceId = deviceId == null ? "" : deviceId;
            this.deviceName = deviceName == null ? "" : deviceName;
            this.clock = clock;
            this.rng = rng == null ? new SecureRandom() : rng;
        }

        /**
         * A PC asks to pair. Opens a fresh 120 s window for it, or returns false when a
         * different PC already owns the code on screen (the caller answers "busy").
         * A repeated request from the same PC during its live window is idempotent: the
         * code, nonce and countdown stay untouched so retransmitted pair_begin datagrams
         * cannot invalidate the pair_begin_ok the PC is already holding.
         */
        public synchronized boolean begin(String pcId, String pcName) {
            if (pcId == null || pcId.isEmpty()) return false;
            long now = clock.now();
            if (active && now - startedAt < PAIR_TTL_MS) {
                return pcId.equals(this.pcId);
            }
            if (active) retireLocked(false);
            if (lastNonce != null) { wipe(lastNonce); lastNonce = null; }
            this.pcId = pcId;
            this.pcName = pcName == null ? "" : pcName;
            code = String.format(Locale.US, "%06d", rng.nextInt(1_000_000));
            nonce = new byte[NONCE_BYTES];
            rng.nextBytes(nonce);
            failures = 0;
            startedAt = now;
            burned = false;
            active = true;
            return true;
        }

        public synchronized boolean isActive() {
            return active && clock.now() - startedAt < PAIR_TTL_MS;
        }

        /** The PC that owns the code currently on screen, or null when no window is live. */
        public synchronized String pcId() {
            return isActive() ? pcId : null;
        }

        /** Display name of the PC that asked for the code, or null when no window is live. */
        public synchronized String pcName() {
            return isActive() ? pcName : null;
        }

        /** "482913" while pairing, else null. */
        public synchronized String code() {
            return isActive() ? code : null;
        }

        /** "482 913" for display while pairing, else null. */
        public synchronized String formattedCode() {
            String c = code();
            return c == null ? null : c.substring(0, 3) + " " + c.substring(3);
        }

        /** 32-hex nonce to echo in pair_begin_ok, or null when no window is live. */
        public synchronized String nonceHex() {
            return isActive() && nonce != null ? hex(nonce) : null;
        }

        public synchronized int remainingSeconds() {
            if (!isActive()) return 0;
            long left = PAIR_TTL_MS - (clock.now() - startedAt);
            if (left <= 0) return 0;
            return (int) ((left + 999) / 1000);
        }

        public synchronized int remainingMillis() {
            if (!isActive()) return 0;
            long left = PAIR_TTL_MS - (clock.now() - startedAt);
            return (int) Math.max(0, Math.min(PAIR_TTL_MS, left));
        }

        public synchronized void cancel() {
            retireLocked(false);
            burned = false;
        }

        /**
         * Drops the live window. With rememberNonce the retired nonce is kept only so a
         * later request can be told "locked" (burned window) or "expired" instead of
         * being silently ignored. All other secrets are wiped immediately.
         */
        private void retireLocked(boolean rememberNonce) {
            active = false;
            code = null;
            failures = 0;
            pcId = null;
            pcName = null;
            if (lastNonce != null) { wipe(lastNonce); lastNonce = null; }
            if (nonce != null) {
                if (rememberNonce) lastNonce = nonce.clone();
                wipe(nonce);
            }
            nonce = null;
        }

        /**
         * Replies to a pair_request. Returns null (silently ignore) when the request is
         * addressed to another PC's window or to a nonce that is not on screen.
         */
        public synchronized PairOutcome onPairRequest(Message msg) {
            String pcNonceHex = msg.pcNonce.toLowerCase(Locale.ROOT);
            String phoneNonceHex = msg.phoneNonce.toLowerCase(Locale.ROOT);
            long now = clock.now();
            if (active && now - startedAt >= PAIR_TTL_MS) {
                // The window ran out before the request was processed: burn the code.
                retireLocked(true);
                return fail(REASON_EXPIRED, pcNonceHex, phoneNonceHex);
            }
            if (!active) {
                boolean wasBurned = burned && lastNonce != null
                        && constantTimeEquals(unhex(phoneNonceHex), lastNonce);
                return fail(wasBurned ? REASON_LOCKED : REASON_EXPIRED, pcNonceHex, phoneNonceHex);
            }
            if (pcId == null || !pcId.equals(msg.id)) {
                // A different PC cannot guess against (or disturb) this window.
                return null;
            }
            byte[] pn = unhex(phoneNonceHex);
            if (pn == null || pn.length != NONCE_BYTES || !constantTimeEquals(pn, nonce)) {
                // Not addressed to the code that is on screen right now: ignore entirely.
                return null;
            }
            byte[] cn = unhex(pcNonceHex);
            byte[] proof = msg.proofBytes();
            byte[] sealed = msg.sealedBytes();
            String pcId = msg.id == null ? "" : msg.id;
            if (cn == null || cn.length != NONCE_BYTES || proof == null || proof.length != 32
                    || sealed == null || sealed.length != TOKEN_BYTES || pcId.isEmpty()) {
                return fail(REASON_CODE, pcNonceHex, phoneNonceHex);
            }
            byte[] key = deriveKey(code, nonce, cn);
            byte[] expected = requestProof(key, pcId, cn, nonce);
            boolean match = constantTimeEquals(expected, proof);
            wipe(expected);
            if (!match) {
                wipe(key);
                failures++;
                if (failures >= MAX_FAILURES) {
                    retireLocked(true);
                    burned = true;
                    return fail(REASON_LOCKED, pcNonceHex, phoneNonceHex);
                }
                return fail(REASON_CODE, pcNonceHex, phoneNonceHex);
            }
            byte[] token = xorSeal(key, cn, nonce, sealed);
            byte[] okProof = okProof(key, pcId, cn, nonce);
            wipe(key);
            // Success burns the code and the nonce immediately.
            retireLocked(true);
            burned = false;
            String reply = buildPairOk(deviceId, deviceName, pcNonceHex, phoneNonceHex, okProof);
            return new PairOutcome(true, "", pcNonceHex, phoneNonceHex, reply, token, pcId);
        }

        private PairOutcome fail(String reason, String pcNonceHex, String phoneNonceHex) {
            String reply = buildPairFail(deviceId, pcNonceHex, phoneNonceHex, reason);
            return new PairOutcome(false, reason, pcNonceHex, phoneNonceHex, reply, null, "");
        }
    }

    // ---------------------------------------------------------------- addresses / manual targets

    /** Strict dotted-quad IPv4 parser (no DNS, no IPv6 literals). Returns null when invalid. */
    public static byte[] parseIpv4(String text) {
        if (text == null) return null;
        String s = text.trim();
        String[] parts = s.split("\\.", -1);
        if (parts.length != 4) return null;
        byte[] out = new byte[4];
        for (int i = 0; i < 4; i++) {
            String p = parts[i];
            if (p.isEmpty() || p.length() > 3) return null;
            int v = 0;
            for (int j = 0; j < p.length(); j++) {
                char c = p.charAt(j);
                if (c < '0' || c > '9') return null;
                v = v * 10 + (c - '0');
            }
            if (v > 255) return null;
            if (p.length() > 1 && p.charAt(0) == '0') return null;
            out[i] = (byte) v;
        }
        return out;
    }

    public static String formatIpv4(byte[] ip) {
        return (ip[0] & 0xFF) + "." + (ip[1] & 0xFF) + "." + (ip[2] & 0xFF) + "." + (ip[3] & 0xFF);
    }

    public static boolean isLoopbackIpv4(byte[] ip) {
        return (ip[0] & 0xFF) == 127;
    }

    /** Broadcast address for a /prefix netmask on the given local IPv4 address. */
    public static String subnetBroadcast(byte[] ip, byte[] mask) {
        byte[] b = new byte[4];
        for (int i = 0; i < 4; i++) b[i] = (byte) ((ip[i] | ~mask[i]) & 0xFF);
        return formatIpv4(b);
    }

    /** A manual target: either a plain IP (discovery port defaults to 27185) or IP:port. */
    public static final class Target {
        public final String host;
        public final int port;

        public Target(String host, int port) {
            this.host = host;
            this.port = port;
        }

        public String key() {
            return host + ":" + port;
        }

        @Override
        public String toString() {
            return port == DEFAULT_LAN_PORT ? host : host + ":" + port;
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Target)) return false;
            Target t = (Target) o;
            return port == t.port && host.equals(t.host);
        }

        @Override
        public int hashCode() {
            return host.hashCode() * 31 + port;
        }
    }

    /** Parses "192.168.1.5" or "192.168.1.5:27185"; null when the text is not an IPv4[:port]. */
    public static Target parseTarget(String text) {
        if (text == null) return null;
        String s = text.trim();
        if (s.isEmpty()) return null;
        String host = s;
        int port = DEFAULT_LAN_PORT;
        int colon = s.indexOf(':');
        if (colon >= 0) {
            if (s.indexOf(':', colon + 1) >= 0) return null;
            host = s.substring(0, colon).trim();
            String p = s.substring(colon + 1).trim();
            if (p.isEmpty() || p.length() > 5) return null;
            int v = 0;
            for (int i = 0; i < p.length(); i++) {
                char c = p.charAt(i);
                if (c < '0' || c > '9') return null;
                v = v * 10 + (c - '0');
            }
            if (v < 1 || v > 65535) return null;
            port = v;
        }
        byte[] ip = parseIpv4(host);
        if (ip == null) return null;
        if (isLoopbackIpv4(ip) || (ip[0] & 0xFF) == 0) return null;
        return new Target(formatIpv4(ip), port);
    }

    public static String encodeTargets(List<Target> targets) {
        StringBuilder sb = new StringBuilder();
        if (targets != null) {
            for (Target t : targets) {
                if (t == null) continue;
                if (sb.length() > 0) sb.append(';');
                sb.append(t.key());
            }
        }
        return sb.toString();
    }

    public static List<Target> decodeTargets(String encoded) {
        List<Target> out = new ArrayList<>();
        if (encoded == null || encoded.isEmpty()) return out;
        for (String part : encoded.split(";")) {
            // Only the exact persisted form is trusted (no default-port shorthand here).
            String p = part.trim();
            int c = p.lastIndexOf(':');
            if (c <= 0) continue;
            Target t = parseTarget(p.substring(0, c) + ":" + p.substring(c + 1));
            if (t != null && !out.contains(t)) out.add(t);
        }
        return out;
    }
}
