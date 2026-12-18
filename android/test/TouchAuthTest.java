package com.droidextend;

/** Plain-JVM checks for the ADR-011 auth wire bytes. */
public final class TouchAuthTest {

    private static int checks;
    private static int failed;

    private static void check(boolean ok, String name) {
        checks++;
        if (!ok) {
            failed++;
            System.out.println("FAIL " + name);
        }
    }

    private static void eq(String got, String want, String name) {
        check(want.equals(got), name + " (got " + got + " want " + want + ")");
    }

    public static void main(String[] args) {
        byte[] secret = new byte[32];
        for (int i = 0; i < 32; i++) {
            secret[i] = (byte) i;
        }
        // Frozen vector from tools/tmp/stage6-contract.md (secret 00..1f, nonce 0x11223344).
        byte[] challenge = hexBytes("0701a0010044332211");
        check(TouchAuth.isChallenge(challenge, 0), "challenge detected");
        eq(TouchAuth.hex(TouchAuth.nonceFromChallenge(challenge, 0)), "44332211", "nonce bytes");
        eq(TouchAuth.hex(TouchAuth.proof(secret, hexBytes("44332211"))),
                "f1025801822045d2e282f36783648e02", "proof vector");
        eq(TouchAuth.hex(TouchAuth.hmacSha256(secret,
                        concat("DroidExtend touch auth v1".getBytes(java.nio.charset.StandardCharsets.US_ASCII),
                                hexBytes("44332211")))),
                "f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f",
                "full hmac vector");
        eq(TouchAuth.hex(TouchAuth.responseRecords(secret, hexBytes("44332211"))),
                "0701a10100f1025801" + "0702a10100822045d2"
                        + "0703a10100e282f367" + "0704a1010083648e02",
                "response vector");

        // Record layout: action=7, x=0xA101+i LE, y=1 LE, z=proof chunk LE.
        byte[] resp = TouchAuth.responseRecords(secret, hexBytes("44332211"));
        check(resp.length == 36, "36 response bytes");
        check((resp[0] & 0xFF) == 7 && (resp[9] & 0xFF) == 7
                && (resp[18] & 0xFF) == 7 && (resp[27] & 0xFF) == 7, "action 7 on all 4");
        check(TouchAuth.u16(resp, 1) == 0xA101 && TouchAuth.u16(resp, 10) == 0xA102
                && TouchAuth.u16(resp, 19) == 0xA103 && TouchAuth.u16(resp, 28) == 0xA104,
                "x increments");
        check(TouchAuth.u16(resp, 3) == 1 && TouchAuth.u16(resp, 12) == 1, "y=1");

        // Not-challenge inputs.
        check(!TouchAuth.isChallenge(hexBytes("0701a10100f1025801"), 0), "response is not challenge");
        check(!TouchAuth.isChallenge(hexBytes("010001000000000000"), 0), "down is not challenge");
        check(!TouchAuth.isChallenge(hexBytes("0701a00100443322"), 0), "short is not challenge");
        check(!TouchAuth.isChallenge(null, 0), "null is not challenge");
        check(TouchAuth.isChallenge(concat(hexBytes("ffffffffffffffffff"), challenge), 9),
                "challenge at offset");

        // Secret parsing: exactly 32 bytes of hex, separators tolerated.
        StringBuilder hex = new StringBuilder();
        for (int i = 0; i < 32; i++) {
            hex.append(String.format("%02x", i));
        }
        byte[] parsed = TouchAuth.parseSecret(hex.toString().toUpperCase());
        check(parsed != null && java.util.Arrays.equals(parsed, secret), "parse upper-case");
        check(java.util.Arrays.equals(TouchAuth.parseSecret(
                "00:01:02:03:04:05:06:07:08:09:0a:0b:0c:0d:0e:0f:"
                        + "10:11:12:13:14:15:16:17:18:19:1a:1b:1c:1d:1e:1f"), secret),
                "parse colon separated");
        check(TouchAuth.parseSecret(null) == null, "null secret");
        check(TouchAuth.parseSecret("") == null, "empty secret");
        check(TouchAuth.parseSecret(hex.toString().substring(1)) == null, "short secret");
        check(TouchAuth.parseSecret(hex + "00") == null, "long secret");
        check(TouchAuth.parseSecret("zz" + hex.substring(2)) == null, "non-hex secret");
        eq(TouchAuth.formatSecret(parsed), hex.toString(), "canonical format");

        // Fingerprint is a short stable SHA-256 prefix.
        eq(TouchAuth.fingerprint(secret), TouchAuth.hex(TouchAuth.sha256(secret)).substring(0, 8), "fingerprint");
        check(TouchAuth.fingerprint(secret).length() == 8, "fingerprint length");
        byte[] other = secret.clone();
        other[0] = 1;
        check(!TouchAuth.fingerprint(other).equals(TouchAuth.fingerprint(secret)), "fingerprint differs");
        check(TouchAuth.fingerprint(null).isEmpty(), "empty fingerprint");

        // Proof depends on both secret and nonce.
        check(!TouchAuth.hex(TouchAuth.proof(other, hexBytes("44332211"))).equals(
                TouchAuth.hex(TouchAuth.proof(secret, hexBytes("44332211")))), "secret changes proof");
        check(!TouchAuth.hex(TouchAuth.proof(secret, hexBytes("11223344"))).equals(
                TouchAuth.hex(TouchAuth.proof(secret, hexBytes("44332211")))), "nonce changes proof");

        if (failed > 0) {
            System.out.println("TouchAuthTest: " + (checks - failed) + "/" + checks + " passed, " + failed + " FAILED");
            System.exit(1);
        }
        System.out.println("TouchAuthTest: " + checks + "/" + checks + " passed");
    }

    private static byte[] concat(byte[] a, byte[] b) {
        byte[] out = new byte[a.length + b.length];
        System.arraycopy(a, 0, out, 0, a.length);
        System.arraycopy(b, 0, out, a.length, b.length);
        return out;
    }

    private static byte[] hexBytes(String s) {
        byte[] out = new byte[s.length() / 2];
        for (int i = 0; i < out.length; i++) {
            out[i] = (byte) Integer.parseInt(s.substring(i * 2, i * 2 + 2), 16);
        }
        return out;
    }
}
