package com.droidextend;

import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Plain-JVM checks for the lan1 wire format, pairing crypto and pairing state machine.
 * Expected crypto values were computed independently with Node.js crypto HMAC-SHA256 (not with code
 * from this repository).
 */
public final class LanProtocolTest {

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

    private static byte[] ascii(String s) {
        return s.getBytes(StandardCharsets.US_ASCII);
    }

    private static byte[] range(int from, int toExclusive) {
        byte[] out = new byte[toExclusive - from];
        for (int i = from; i < toExclusive; i++) out[i - from] = (byte) i;
        return out;
    }

    private static final String CODE = "482913";
    private static final String PC_ID = "pc-test-01";
    // phone_nonce = 000102...0f, pc_nonce = 101112...1f
    private static final String PHONE_NONCE = "000102030405060708090a0b0c0d0e0f";
    private static final String PC_NONCE = "101112131415161718191a1b1c1d1e1f";
    private static final String K_HEX = "7a014ca8c36650a119d77c08ec739cc96cff806173ae66f5b5fb31b19f48fe7d";
    private static final String REQ_HEX = "98659b1bb14bd79012d7e83569221406e53d35cb0507271d7047746e2ae9cdf9";
    private static final String OK_HEX = "9314b2e7bef766a2927f664da9f936f42fbd5d3e85f757d8b519fadcc5554860";
    private static final String KS_HEX = "52c20fdfdcec210f31da008fcd9a04af4ed8f24ddb6be020ab1f42a07126f3a2";
    private static final String TOKEN_HEX = "5a5b58595e5f5c5d52535051565754554a4b48494e4f4c4d4243404146474445";
    private static final String SEALED_HEX = "0899578682b37d52638950de9bcd50fa0493ba049524ac6de95c02e13761b7e7";
    private static final String FORGET_NONCE = "00112233445566778899aabbccddeeff";
    private static final String FORGET_HEX = "1451df107ec7a9a07d08a2bb3365463dc7797e2d570bfd4b6d1d13d5dfc0cf03";

    private static final class FakeClock implements LanProtocol.Clock {
        final AtomicLong now = new AtomicLong(1_000_000);

        @Override
        public long now() {
            return now.get();
        }
    }

    private static String pairRequest(LanProtocol.PairingSession s, String pcId, String pcNonceHex, String proofHex, String sealedHex) {
        return "{\"dx\":\"lan1\",\"type\":\"pair_request\",\"id\":\"" + pcId + "\",\"name\":\"DESKTOP-TEST\",\"ver\":\"3.4.0\","
                + "\"pc_nonce\":\"" + pcNonceHex + "\",\"phone_nonce\":\"" + s.nonceHex() + "\",\"proof\":\"" + proofHex
                + "\",\"sealed\":\"" + sealedHex + "\",\"port\":27185,\"host_port\":27183,\"touch_port\":27184}";
    }

    public static void main(String[] args) {
        cryptoVectors();
        stateMachine();
        wireFormat();
        targetsAndAddresses();

        System.out.println("LanProtocolTest: " + (checks - failed) + "/" + checks + " passed");
        if (failed > 0) System.exit(1);
    }

    private static void cryptoVectors() {
        byte[] pn = LanProtocol.unhex(PHONE_NONCE);
        byte[] cn = LanProtocol.unhex(PC_NONCE);
        byte[] k = LanProtocol.deriveKey(CODE, pn, cn);
        eq(LanProtocol.hex(k), K_HEX, "KDF 4096-round key");
        eq(LanProtocol.hex(LanProtocol.requestProof(k, PC_ID, cn, pn)), REQ_HEX, "pair_request proof");
        eq(LanProtocol.hex(LanProtocol.tokenKeystream(k, cn, pn)), KS_HEX, "token keystream");
        byte[] token = LanProtocol.unhex(TOKEN_HEX);
        // XOR is self-inverse: sealing the plaintext gives SEALED and opening it gives the token.
        eq(LanProtocol.hex(LanProtocol.xorSeal(k, cn, pn, token)), SEALED_HEX, "sealed token");
        eq(LanProtocol.hex(LanProtocol.xorSeal(k, cn, pn, LanProtocol.unhex(SEALED_HEX))), TOKEN_HEX, "open sealed token");
        eq(LanProtocol.hex(LanProtocol.forgetProof(token, FORGET_NONCE)), FORGET_HEX, "forget proof");
        check(LanProtocol.verifyForget(token, FORGET_NONCE, LanProtocol.unhex(FORGET_HEX)), "forget proof verifies");
        check(!LanProtocol.verifyForget(token, FORGET_NONCE + "00", LanProtocol.unhex(FORGET_HEX)), "forget proof bound to nonce");
        check(!LanProtocol.verifyForget(LanProtocol.unhex(TOKEN_HEX.replace('5', '4')), FORGET_NONCE, LanProtocol.unhex(FORGET_HEX)), "forget proof bound to token");
        check(!LanProtocol.verifyForget(new byte[31], FORGET_NONCE, LanProtocol.unhex(FORGET_HEX)), "forget token length checked");
        check(LanProtocol.constantTimeEquals(token, token) && !LanProtocol.constantTimeEquals(token, new byte[32]), "constant-time compare");
        check(!LanProtocol.constantTimeEquals(token, LanProtocol.unhex(TOKEN_HEX.substring(0, 62) + "0")), "single hex digit diff");

        // A different code must not derive the same key.
        check(!LanProtocol.hex(LanProtocol.deriveKey("482914", pn, cn)).equals(K_HEX), "code changes the key");
        // Code is exactly six ASCII digits, hex is lower case and fixed width.
        eq(LanProtocol.hex(new byte[]{0x00, 0x0a, (byte) 0xff}), "000aff", "lower-case hex");
        eq(LanProtocol.hex(new byte[0]), "", "empty hex");
    }

    private static void stateMachine() {
        FakeClock clock = new FakeClock();
        SecureRandom rng = new SecureRandom();
        LanProtocol.PairingSession s = new LanProtocol.PairingSession("phone-id-01", "Pixel Test", clock, rng);
        check(!s.isActive() && s.code() == null, "inactive before pairing");
        check(s.onPairRequest(new LanProtocol.Message()).reason.equals("expired"), "inactive answers expired");

        check(s.begin(PC_ID, "DESKTOP-TEST"), "first pair_begin opens a window");
        String code = s.code();
        check(code != null && code.matches("[0-9]{6}"), "six digit code");
        check(s.isActive(), "active after begin");
        eq(s.pcId(), PC_ID, "session remembers pc id");
        eq(s.pcName(), "DESKTOP-TEST", "session remembers pc name");
        eq(s.formattedCode(), code.substring(0, 3) + " " + code.substring(3), "formatted code");
        String n1 = s.nonceHex();
        check(n1 != null && n1.matches("[0-9a-f]{32}"), "32-hex phone nonce");
        check(s.remainingSeconds() == 120, "120 seconds at start");
        clock.now.addAndGet(23_000);
        check(s.remainingSeconds() == 97, "countdown 97 after 23s");
        eq(s.nonceHex(), n1, "nonce stable within one window");

        // Wrong code, wrong proof: counted, still active.
        byte[] pn = LanProtocol.unhex(PHONE_NONCE);
        byte[] cn = LanProtocol.unhex(PC_NONCE);
        byte[] tokenWanted = LanProtocol.unhex(TOKEN_HEX);
        byte[] wrongKey = LanProtocol.deriveKey("000000".equals(code) ? "111111" : "000000", pn, cn);
        String sealedHex = LanProtocol.hex(LanProtocol.xorSeal(LanProtocol.deriveKey(code, pn, cn), cn, pn, tokenWanted));
        String wrongProof = LanProtocol.hex(LanProtocol.requestProof(wrongKey, PC_ID, cn, pn));
        LanProtocol.Message bad = LanProtocol.parse(pairRequest(s, PC_ID, PC_NONCE, wrongProof, SEALED_HEX));
        check(bad != null && "pair_request".equals(bad.type), "pair_request parses");
        LanProtocol.PairOutcome o1 = s.onPairRequest(bad);
        check(o1 != null && !o1.ok && "code".equals(o1.reason), "wrong proof -> code");
        check(o1.replyJson.contains("\"type\":\"pair_fail\"") && o1.replyJson.contains("\"reason\":\"code\""), "pair_fail json");
        check(o1.replyJson.contains(n1) && o1.replyJson.contains(PC_NONCE), "pair_fail echoes nonces");
        check(s.isActive() && s.nonceHex().equals(n1), "code survives a wrong guess");

        // Request addressed to another phone_nonce is ignored (no reply, no failure counted).
        LanProtocol.Message other = LanProtocol.parse(pairRequest(s, PC_ID, PC_NONCE, wrongProof, sealedHex).replace(n1, "ffffffffffffffffffffffffffffffff"));
        check(s.onPairRequest(other) == null, "foreign phone_nonce ignored");
        // A request claiming another PC id is ignored before any failure is counted.
        LanProtocol.Message wrongPc = LanProtocol.parse(pairRequest(s, "pc-other", PC_NONCE, "00", SEALED_HEX));
        check(s.onPairRequest(wrongPc) == null, "pair_request from another pc ignored");
        check(s.isActive() && code.equals(s.code()) && n1.equals(s.nonceHex()) && PC_ID.equals(s.pcId()), "other pc leaves the window untouched");
        // A truncated / malformed proof from the right nonce is a failure, not a crash.
        LanProtocol.Message shortProof = LanProtocol.parse(pairRequest(s, PC_ID, PC_NONCE, "00", SEALED_HEX));
        check("code".equals(s.onPairRequest(shortProof).reason), "short proof rejected as code");

        // Correct request with the nonce picked at start; the session was started with a random
        // code, so recompute K from what the session shows. Real K vector is checked above.
        // Use a deterministic session for the success path instead (next block).
        s.cancel();
        check(!s.isActive() && s.code() == null && s.nonceHex() == null, "cancel clears code/nonce");
        check(s.pcId() == null && s.pcName() == null, "cancel clears pc identity");
        check("expired".equals(s.onPairRequest(bad).reason), "cancelled answers expired");

        beginRules();
        successPath();
        failureCounter();
        expiry();
    }

    /** pair_begin ownership rules: one live window, idempotent retries, released on cancel/expiry. */
    private static void beginRules() {
        FakeClock clock = new FakeClock();
        LanProtocol.PairingSession s = new LanProtocol.PairingSession("phone-id-01", "Phone", clock, new SecureRandom());
        check(!s.begin(null, "x") && !s.begin("", "x"), "empty pc id cannot begin");
        check(s.pcId() == null && s.pcName() == null, "no pc identity before begin");
        check(s.begin("pc-a", "DESKTOP-A"), "pc-a begins");
        String code1 = s.code();
        String nonce1 = s.nonceHex();
        clock.now.addAndGet(5_000);

        // A retransmitted pair_begin from the owner is idempotent: same code, nonce and countdown.
        check(s.begin("pc-a", "DESKTOP-A"), "same pc retransmit accepted");
        eq(s.code(), code1, "retransmit keeps code");
        eq(s.nonceHex(), nonce1, "retransmit keeps nonce");
        eq(s.pcId(), "pc-a", "retransmit keeps pc id");
        eq(s.pcName(), "DESKTOP-A", "retransmit keeps pc name");
        check(s.remainingSeconds() == 115, "retransmit does not reset the countdown");

        // Another PC is refused and cannot disturb the owner's window.
        check(!s.begin("pc-b", "DESKTOP-B"), "different pc gets false (busy)");
        eq(s.code(), code1, "busy pc leaves code alone");
        eq(s.nonceHex(), nonce1, "busy pc leaves nonce alone");
        eq(s.pcId(), "pc-a", "busy pc leaves owner alone");
        eq(s.pcName(), "DESKTOP-A", "busy pc leaves display name alone");
        check(s.remainingSeconds() == 115, "busy pc leaves countdown alone");

        // Cancelling releases the window for another PC with a fresh nonce.
        s.cancel();
        check(!s.isActive() && s.pcId() == null && s.pcName() == null, "cancel releases the owner");
        check(s.begin("pc-b", "DESKTOP-B"), "another pc may begin after cancel");
        eq(s.pcId(), "pc-b", "new owner recorded");
        eq(s.pcName(), "DESKTOP-B", "new owner name recorded");
        String nonce2 = s.nonceHex();
        check(nonce2 != null && !nonce2.equals(nonce1), "new window has a fresh nonce");
        check(s.code() != null && s.code().matches("[0-9]{6}"), "new window has a six digit code");

        // Naturally expired windows also release ownership; the same PC gets a brand new nonce.
        clock.now.addAndGet(120_000);
        check(!s.isActive() && s.pcId() == null && s.pcName() == null, "expired window has no live owner");
        check(s.begin("pc-b", "DESKTOP-B"), "same pc may begin again after expiry");
        String nonce3 = s.nonceHex();
        check(s.isActive() && nonce3 != null && !nonce3.equals(nonce2), "expired then begin rotates nonce");
        check(s.remainingSeconds() == 120, "fresh window restores full countdown");

        // A pending "locked" marker from the previous window must not leak into a new one.
        String nonceBeforeLock = s.nonceHex();
        String bad = pairRequest(s, "pc-b", PC_NONCE, REQ_HEX, SEALED_HEX);
        for (int i = 0; i < 5; i++) s.onPairRequest(LanProtocol.parse(bad));
        check(!s.isActive() && "locked".equals(s.onPairRequest(LanProtocol.parse(bad)).reason), "five guesses lock the new owner");
        check(s.begin("pc-c", "DESKTOP-C"), "a different pc can begin after lock");
        eq(s.pcId(), "pc-c", "owner after lock");
        check(s.isActive() && s.code() != null && s.code().matches("[0-9]{6}"), "lock then new begin shows a six digit code");
        check(s.nonceHex() != null && !s.nonceHex().equals(nonceBeforeLock), "lock then new begin rotates nonce");
    }

    private static void successPath() {
        FakeClock clock = new FakeClock();
        // SecureRandom stub is hard here; instead loop until the generated code matches CODE is
        // impractical, so drive the success path with the public derive function on the shown code.
        LanProtocol.PairingSession s = new LanProtocol.PairingSession("phone-id-01", "Pixel \"Test\"", clock, new SecureRandom());
        check(s.begin(PC_ID, "DESKTOP"), "begin for success path");
        String code = s.code();
        String nHex = s.nonceHex();
        byte[] pn = LanProtocol.unhex(nHex);
        byte[] cn = LanProtocol.unhex(PC_NONCE);
        byte[] tokenWanted = LanProtocol.unhex(TOKEN_HEX);
        byte[] k = LanProtocol.deriveKey(code, pn, cn);
        String proof = LanProtocol.hex(LanProtocol.requestProof(k, PC_ID, cn, pn));
        String sealed = LanProtocol.hex(LanProtocol.xorSeal(k, cn, pn, tokenWanted));
        String json = "{\"dx\":\"lan1\",\"type\":\"pair_request\",\"id\":\"" + PC_ID + "\",\"name\":\"DESKTOP\",\"ver\":\"3.4.0\",\"pc_nonce\":\""
                + PC_NONCE + "\",\"phone_nonce\":\"" + nHex + "\",\"proof\":\"" + proof + "\",\"sealed\":\"" + sealed
                + "\",\"port\":27185,\"host_port\":27183,\"touch_port\":27184}";
        LanProtocol.Message msg = LanProtocol.parse(json);
        check(msg != null && PC_NONCE.equals(msg.pcNonce) && nHex.equals(msg.phoneNonce), "request fields parsed");
        check(msg.port == 27185 && msg.hostPort == 27183 && msg.touchPort == 27184, "request ports parsed");
        LanProtocol.PairOutcome ok = s.onPairRequest(msg);
        check(ok != null && ok.ok, "correct proof accepted");
        check(ok.token != null && LanProtocol.hex(ok.token).equals(TOKEN_HEX), "unsealed token matches vector");
        check(ok.pcId.equals(PC_ID), "outcome carries pc id");
        String okProofHex = LanProtocol.hex(LanProtocol.okProof(k, PC_ID, cn, pn));
        check(ok.replyJson.contains("\"type\":\"pair_ok\"") && ok.replyJson.contains(okProofHex), "pair_ok carries proof");
        check(ok.replyJson.contains(PC_NONCE) && ok.replyJson.contains(nHex), "pair_ok echoes nonces");
        check(ok.replyJson.contains("Pixel \\\"Test\\\""), "device name escaped in json");
        LanProtocol.Message reply = LanProtocol.parse(ok.replyJson);
        check(reply != null && "pair_ok".equals(reply.type) && reply.proof.equals(okProofHex), "pair_ok json round trip");
        check(!s.isActive() && s.code() == null && s.nonceHex() == null, "success burns the code");
        check(s.pcId() == null && s.pcName() == null, "success ends the session identity");
        check(!ok.replyJson.contains(TOKEN_HEX), "pair_ok never contains the token");
        LanProtocol.PairOutcome again = s.onPairRequest(msg);
        check(again != null && !again.ok && "expired".equals(again.reason), "replayed request after success -> expired");

        // The same PC may ask again after success; the fresh window gets a fresh nonce.
        check(s.begin(PC_ID, "DESKTOP"), "new window after success");
        check(s.nonceHex() != null && !s.nonceHex().equals(nHex), "restart rotates nonce");
        check(s.code() != null && s.code().matches("[0-9]{6}"), "fresh code length");

        // A request addressed to the previous window's nonce is ignored, not answered.
        check(s.onPairRequest(LanProtocol.parse(json)) == null, "request for previous nonce ignored");
    }

    private static void failureCounter() {
        FakeClock clock = new FakeClock();
        LanProtocol.PairingSession s = new LanProtocol.PairingSession("phone-id-01", "Phone", clock, new SecureRandom());
        check(s.begin(PC_ID, "Phone"), "begin for failure counter");
        String code = s.code();
        String nHex = s.nonceHex();
        byte[] pn = LanProtocol.unhex(nHex);
        byte[] cn = LanProtocol.unhex(PC_NONCE);
        String wrongCode = String.format("%06d", (Integer.parseInt(code) + 1) % 1_000_000);
        byte[] wk = LanProtocol.deriveKey(wrongCode, pn, cn);
        String proof = LanProtocol.hex(LanProtocol.requestProof(wk, PC_ID, cn, pn));
        String json = pairRequest(s, PC_ID, PC_NONCE, proof, SEALED_HEX);
        LanProtocol.PairOutcome first = s.onPairRequest(LanProtocol.parse(json));
        check(!first.ok && "code".equals(first.reason), "wrong guess 1 -> code");
        check(s.isActive(), "still active after 1 wrong guesses");
        // Retransmitted pair_begin from the same PC while guesses are pending must not reset
        // the failure counter (otherwise an attacker could guess forever).
        check(s.begin(PC_ID, "Phone"), "owner retransmit during failed guesses accepted");
        check(code.equals(s.code()) && nHex.equals(s.nonceHex()), "owner retransmit during failed guesses keeps code/nonce");
        for (int i = 2; i <= 4; i++) {
            LanProtocol.PairOutcome o = s.onPairRequest(LanProtocol.parse(json));
            check(!o.ok && "code".equals(o.reason), "wrong guess " + i + " -> code");
            check(s.isActive(), "still active after " + i + " wrong guesses");
        }
        LanProtocol.PairOutcome fifth = s.onPairRequest(LanProtocol.parse(json));
        check(!fifth.ok && "locked".equals(fifth.reason), "fifth wrong guess -> locked");
        check(!s.isActive() && s.code() == null && s.nonceHex() == null, "lock burns the code");
        check(s.pcId() == null && s.pcName() == null, "lock ends the session identity");
        LanProtocol.PairOutcome sixth = s.onPairRequest(LanProtocol.parse(json));
        check(!sixth.ok && "locked".equals(sixth.reason), "same window stays locked");
        // Also with the right proof, a burned code can never be used again.
        byte[] k = LanProtocol.deriveKey(code, pn, cn);
        String goodProof = LanProtocol.hex(LanProtocol.requestProof(k, PC_ID, cn, pn));
        String burnedJson = "{\"dx\":\"lan1\",\"type\":\"pair_request\",\"id\":\"" + PC_ID + "\",\"name\":\"PC\",\"ver\":\"3.4.0\",\"pc_nonce\":\""
                + PC_NONCE + "\",\"phone_nonce\":\"" + nHex + "\",\"proof\":\"" + goodProof + "\",\"sealed\":\"" + SEALED_HEX + "\"}";
        LanProtocol.PairOutcome afterBurn = s.onPairRequest(LanProtocol.parse(burnedJson));
        check(!afterBurn.ok && "locked".equals(afterBurn.reason), "burned code rejects even the right proof");
        check(s.begin(PC_ID, "Phone"), "new code after lock");
        check(s.isActive() && s.code() != null, "new code after lock");
        LanProtocol.PairOutcome fresh = s.onPairRequest(LanProtocol.parse(json.replace(nHex, s.nonceHex())));
        check(!fresh.ok && "code".equals(fresh.reason), "fresh window counts wrong guesses again");

        // Two wrong guesses then the right one: the correct proof still succeeds.
        LanProtocol.PairingSession s2 = new LanProtocol.PairingSession("phone-id-01", "Phone", clock, new SecureRandom());
        check(s2.begin(PC_ID, "Phone"), "begin for two-wrong recovery");
        String c2 = s2.code();
        String n2 = s2.nonceHex();
        byte[] pn2 = LanProtocol.unhex(n2);
        byte[] wk2 = LanProtocol.deriveKey(String.format("%06d", (Integer.parseInt(c2) + 7) % 1_000_000), pn2, cn);
        String bad2 = pairRequest(s2, PC_ID, PC_NONCE, LanProtocol.hex(LanProtocol.requestProof(wk2, PC_ID, cn, pn2)), SEALED_HEX);
        check("code".equals(s2.onPairRequest(LanProtocol.parse(bad2)).reason), "wrong #1");
        check("code".equals(s2.onPairRequest(LanProtocol.parse(bad2)).reason), "wrong #2");
        byte[] k2 = LanProtocol.deriveKey(c2, pn2, cn);
        byte[] tok2 = range(0x30, 0x50);
        String good2 = pairRequest(s2, PC_ID, PC_NONCE, LanProtocol.hex(LanProtocol.requestProof(k2, PC_ID, cn, pn2)), LanProtocol.hex(LanProtocol.xorSeal(k2, cn, pn2, tok2)));
        LanProtocol.PairOutcome ok2 = s2.onPairRequest(LanProtocol.parse(good2));
        check(ok2.ok && LanProtocol.hex(ok2.token).equals(LanProtocol.hex(tok2)), "right proof after two wrong guesses succeeds");
    }

    private static void expiry() {
        FakeClock clock = new FakeClock();
        LanProtocol.PairingSession s = new LanProtocol.PairingSession("phone-id-01", "Phone", clock, new SecureRandom());
        check(s.begin(PC_ID, "Phone"), "begin for expiry test");
        String nHex = s.nonceHex();
        clock.now.addAndGet(119_000);
        check(s.isActive() && s.remainingSeconds() == 1, "active at 119s");
        clock.now.addAndGet(1_000);
        check(!s.isActive() && s.code() == null && s.nonceHex() == null && s.remainingSeconds() == 0, "expired at 120s");
        check(s.pcId() == null && s.pcName() == null, "expired window has no live pc identity");
        byte[] pn = LanProtocol.unhex(nHex);
        byte[] cn = LanProtocol.unhex(PC_NONCE);
        String json = "{\"dx\":\"lan1\",\"type\":\"pair_request\",\"id\":\"" + PC_ID + "\",\"name\":\"PC\",\"ver\":\"3.4.0\",\"pc_nonce\":\"" + PC_NONCE
                + "\",\"phone_nonce\":\"" + nHex + "\",\"proof\":\"" + REQ_HEX + "\",\"sealed\":\"" + SEALED_HEX + "\"}";
        LanProtocol.PairOutcome o = s.onPairRequest(LanProtocol.parse(json));
        check(o != null && !o.ok && "expired".equals(o.reason), "request after expiry -> expired");
        check(o.replyJson.contains(nHex), "pair_fail echoes phone nonce after expiry");
        clock.now.addAndGet(5000);
        check(s.onPairRequest(LanProtocol.parse(json)) != null, "late retry still gets a reply");
        check(s.begin("pc-next", "Next PC"), "begin after expiry is accepted");
        eq(s.pcId(), "pc-next", "expired owner replaced");
        check(s.nonceHex() != null && !s.nonceHex().equals(nHex), "post-expiry window has a different nonce");
        check(LanProtocol.unhex(nHex).length == 16 && pn.length == 16 && cn.length == 16, "nonce length sanity");
    }

    private static void wireFormat() {
        String a = LanProtocol.buildAnnounce("abc123", "Pixel 9 Pro", "3.4.0", 27185);
        eq(a, "{\"dx\":\"lan1\",\"type\":\"announce\",\"id\":\"abc123\",\"name\":\"Pixel 9 Pro\",\"ver\":\"3.4.0\",\"port\":27185}", "announce without pairing fields");
        LanProtocol.Message m = LanProtocol.parse(a);
        check(m != null && "announce".equals(m.type) && "abc123".equals(m.id) && "Pixel 9 Pro".equals(m.name) && m.port == 27185, "announce round trip");
        check(!a.contains("nonce") && !a.contains("pair"), "announce carries neither pair nor nonce");
        String p = LanProtocol.buildAnnounce("abc123", "Pixel \"9\" \\ Pro", "3.4.0", 27185);
        check(!p.contains("nonce") && !p.contains("pair"), "escaped announce still has no pairing fields");
        LanProtocol.Message pm = LanProtocol.parse(p);
        check(pm != null && "Pixel \"9\" \\ Pro".equals(pm.name) && pm.nonce.isEmpty(), "escaped device name round trip");

        // PC -> phone: ask for a pairing code.
        String beginReq = "{\"dx\":\"lan1\",\"type\":\"pair_begin\",\"id\":\"pc-01\",\"name\":\"DESKTOP-ABC\",\"ver\":\"3.4.0\",\"extra\":[1,2]}";
        LanProtocol.Message bg = LanProtocol.parse(beginReq);
        check(bg != null && LanProtocol.TYPE_PAIR_BEGIN.equals(bg.type) && "pc-01".equals(bg.id)
                && "DESKTOP-ABC".equals(bg.name) && "3.4.0".equals(bg.ver), "pair_begin parses id/name/ver");
        check(bg != null && bg.ttl == -1, "pair_begin without ttl defaults to -1");

        // Phone -> PC: the fresh nonce plus its lifetime, or a busy refusal.
        String beginOk = LanProtocol.buildPairBeginOk("pc-01", PHONE_NONCE, 120);
        eq(beginOk, "{\"dx\":\"lan1\",\"type\":\"pair_begin_ok\",\"id\":\"pc-01\",\"nonce\":\"" + PHONE_NONCE + "\",\"ttl\":120}", "pair_begin_ok exact json");
        LanProtocol.Message bm = LanProtocol.parse(beginOk);
        check(bm != null && LanProtocol.TYPE_PAIR_BEGIN_OK.equals(bm.type) && "pc-01".equals(bm.id)
                && PHONE_NONCE.equals(bm.nonce) && bm.ttl == 120, "pair_begin_ok round trip");
        check(!beginOk.contains("token") && !beginOk.contains("proof"), "pair_begin_ok carries no secret beyond the one-time nonce");
        String quotedId = LanProtocol.buildPairBeginOk("pc \"x\"", PHONE_NONCE, 120);
        LanProtocol.Message qm = LanProtocol.parse(quotedId);
        check(qm != null && "pc \"x\"".equals(qm.id) && PHONE_NONCE.equals(qm.nonce), "pair_begin_ok escapes pc id");

        String beginFail = LanProtocol.buildPairBeginFail("pc-01", LanProtocol.REASON_BUSY);
        eq(beginFail, "{\"dx\":\"lan1\",\"type\":\"pair_begin_fail\",\"id\":\"pc-01\",\"reason\":\"busy\"}", "pair_begin_fail exact json");
        LanProtocol.Message bf = LanProtocol.parse(beginFail);
        check(bf != null && LanProtocol.TYPE_PAIR_BEGIN_FAIL.equals(bf.type) && "pc-01".equals(bf.id)
                && "busy".equals(bf.reason) && bf.ttl == -1, "pair_begin_fail round trip");
        check(LanProtocol.parse("{\"dx\":\"lan2\",\"type\":\"pair_begin\",\"id\":\"pc-01\"}") == null, "pair_begin with foreign dx ignored");
        LanProtocol.Message badTtl = LanProtocol.parse("{\"dx\":\"lan1\",\"type\":\"pair_begin_ok\",\"id\":\"pc-01\",\"nonce\":\"" + PHONE_NONCE + "\",\"ttl\":-5}");
        check(badTtl != null && badTtl.ttl == -1, "negative ttl ignored");

        String ack = "{\"dx\":\"lan1\",\"type\":\"ack\",\"id\":\"pc-01\",\"name\":\"DESKTOP-ABC\",\"ver\":\"3.4.0\",\"port\":27185,\"host_port\":27183,\"touch_port\":27184,\"extra\":[1,2,{\"a\":true}]}";
        LanProtocol.Message am = LanProtocol.parse(ack);
        check(am != null && "ack".equals(am.type) && "pc-01".equals(am.id) && "DESKTOP-ABC".equals(am.name) && "3.4.0".equals(am.ver), "ack fields");
        check(am.port == 27185 && am.hostPort == 27183 && am.touchPort == 27184 && am.hasHostPort && am.hasTouchPort, "ack ports");
        LanProtocol.Message minAck = LanProtocol.parse("{\"dx\":\"lan1\",\"type\":\"ack\",\"id\":\"pc-01\"}");
        check(minAck != null && minAck.hostPort == 27183 && minAck.touchPort == 27184 && !minAck.hasHostPort, "ack port defaults");
        check(LanProtocol.parse("{\"dx\":\"lan1\",\"type\":\"ack\",\"id\":\"x\",\"port\":99999}").port == -1, "out-of-range port ignored");
        check(LanProtocol.parse("{\"dx\":\"lan2\",\"type\":\"ack\"}") == null, "foreign dx ignored");
        check(LanProtocol.parse("not json") == null && LanProtocol.parse("") == null && LanProtocol.parse(null) == null, "garbage ignored");
        check(LanProtocol.parse("{\"dx\":\"lan1\"}") == null, "missing type ignored");
        check(LanProtocol.parse("[1,2]") == null, "non-object ignored");
        check(LanProtocol.parse("{\"dx\":\"lan1\",\"type\":\"ack\"} trailing") == null, "trailing garbage ignored");
        check(LanProtocol.parse("{\"dx\":\"lan1\",\"type\":\"ack\",\"id\":\"x\",\"name\":\"a\\nb\"}") != null, "escapes accepted");

        String fo = LanProtocol.buildForgetOk("phone-01", FORGET_NONCE);
        LanProtocol.Message fm = LanProtocol.parse(fo);
        check(fm != null && "forget_ok".equals(fm.type) && "phone-01".equals(fm.id) && FORGET_NONCE.equals(fm.nonce), "forget_ok round trip");
        LanProtocol.Message fr = LanProtocol.parse("{\"dx\":\"lan1\",\"type\":\"forget_request\",\"id\":\"pc-01\",\"nonce\":\"" + FORGET_NONCE + "\",\"proof\":\"" + FORGET_HEX + "\"}");
        check(fr != null && "forget_request".equals(fr.type) && "pc-01".equals(fr.id) && LanProtocol.verifyForget(LanProtocol.unhex(TOKEN_HEX), fr.nonce, fr.proofBytes()), "forget_request verifies");
        LanProtocol.Message pf = LanProtocol.parse("{\"dx\":\"lan1\",\"type\":\"pair_fail\",\"id\":\"phone-01\",\"pc_nonce\":\"" + PC_NONCE + "\",\"phone_nonce\":\"" + PHONE_NONCE + "\",\"reason\":\"busy\"}");
        check(pf != null && "busy".equals(pf.reason) && PC_NONCE.equals(pf.pcNonce) && PHONE_NONCE.equals(pf.phoneNonce), "pair_fail parses");
    }

    private static void targetsAndAddresses() {
        LanProtocol.Target a = LanProtocol.parseTarget("192.168.1.5");
        check(a != null && a.host.equals("192.168.1.5") && a.port == 27185, "plain ip uses default port");
        eq(a.toString(), "192.168.1.5", "default port hidden");
        LanProtocol.Target b = LanProtocol.parseTarget(" 100.64.1.9:28000 ");
        check(b != null && b.host.equals("100.64.1.9") && b.port == 28000, "ip:port");
        eq(b.toString(), "100.64.1.9:28000", "explicit port shown");
        check(LanProtocol.parseTarget("192.168.1.256") == null, "octet overflow rejected");
        check(LanProtocol.parseTarget("192.168.1") == null && LanProtocol.parseTarget("pc.local") == null, "non-ip rejected");
        check(LanProtocol.parseTarget("192.168.1.5:0") == null && LanProtocol.parseTarget("192.168.1.5:70000") == null, "bad port rejected");
        check(LanProtocol.parseTarget("192.168.1.5:") == null && LanProtocol.parseTarget("192.168.1.5:27185:1") == null, "malformed port rejected");
        check(LanProtocol.parseTarget("127.0.0.1") == null && LanProtocol.parseTarget("0.0.0.0") == null, "loopback/any rejected");
        check(LanProtocol.parseTarget("") == null && LanProtocol.parseTarget(null) == null, "empty rejected");
        check(LanProtocol.parseTarget("192.168.01.5") == null, "leading zeros rejected");

        List<LanProtocol.Target> list = new ArrayList<>();
        list.add(a);
        list.add(b);
        String enc = LanProtocol.encodeTargets(list);
        List<LanProtocol.Target> back = LanProtocol.decodeTargets(enc);
        check(back.size() == 2 && back.get(0).equals(a) && back.get(1).equals(b), "targets round trip");
        check(LanProtocol.decodeTargets("").isEmpty() && LanProtocol.decodeTargets(null).isEmpty(), "empty targets");
        check(LanProtocol.decodeTargets("garbage;;bad:port").isEmpty(), "garbage targets skipped");

        check(LanProtocol.parseIpv4("192.168.1.23") != null && LanProtocol.formatIpv4(LanProtocol.parseIpv4("192.168.1.23")).equals("192.168.1.23"), "ipv4 round trip");
        eq(LanProtocol.subnetBroadcast(LanProtocol.parseIpv4("192.168.1.23"), LanProtocol.parseIpv4("255.255.255.0")), "192.168.1.255", "/24 broadcast");
        eq(LanProtocol.subnetBroadcast(LanProtocol.parseIpv4("10.1.2.3"), LanProtocol.parseIpv4("255.255.0.0")), "10.1.255.255", "/16 broadcast");
        eq(LanProtocol.subnetBroadcast(LanProtocol.parseIpv4("172.20.3.4"), LanProtocol.parseIpv4("255.255.252.0")), "172.20.3.255", "/22 broadcast");
        eq(LanProtocol.subnetBroadcast(LanProtocol.parseIpv4("100.100.1.2"), LanProtocol.parseIpv4("255.255.255.255")), "100.100.1.2", "/32 broadcast is self");
        check(LanProtocol.isLoopbackIpv4(LanProtocol.parseIpv4("127.0.0.1")) && !LanProtocol.isLoopbackIpv4(LanProtocol.parseIpv4("192.168.1.1")), "loopback detection");
        check(LanProtocol.parseIpv4("1.2.3.4.5") == null && LanProtocol.parseIpv4("1.2.3.-1") == null, "bad ipv4 rejected");
        eq(String.valueOf(LanProtocol.randomHex(new SecureRandom(), 16).length()), "32", "random hex length");
    }
}
