package com.droidextend;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/**
 * Plain-JVM checks for protocol v2 (DXv2) client crypto: pure ChaCha20,
 * key derivation, handshake lines, downlink decryption and touch encryption.
 *
 * Expected values marked "Rust" were produced by the host implementation
 * (dx_core::crypto, dx_protocol::secure, dx_input::auth) for the fixed inputs
 * below, so the Java side is verified against the host rather than only
 * against itself.
 */
public final class SecureStreamTest {

    // Fixed inputs: token = 00..1f, client nonce = a0..af, server nonce = b0..bf.
    private static final String TOKEN_HEX =
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    private static final String CN_HEX = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
    private static final String SN_HEX = "b0b1b2b3b4b5b6b7b8b9babbbcbdbebf";

    // Rust dx_protocol::secure::client_proof(token, cn, sn) / derive_key outputs.
    private static final String PROOF_HEX =
            "b05ef83a01172b151efd44747d44ee2455c29cf619bf64ca2180539a4a3b50bd";
    private static final String C2S_KEY_HEX =
            "f444745047b97e0fbf91bbeffc5195142f74c46f639e8fac93ee50f4758bf25a";
    private static final String S2C_KEY_HEX =
            "94790f2b60364a39416d94d74bc928227f9a25b7182c0a8f8f2f0f548502e07e";
    private static final String C2S_NONCE_HEX = "5b2df58aebafcf9086c25d07";
    private static final String S2C_NONCE_HEX = "c5e6d18970d4bd76ba62a37c";

    // Rust session_cipher: apply_outgoing(zeros[96]) (s2c) and apply_incoming(zeros[130]) (c2s).
    private static final String S2C_KEYSTREAM_96_HEX =
            "40a2134614a10cc5e4ab5081e51bb39f17db3e7528bfa383b421181012c856f0"
                    + "028a94cf9324e06d18c1b380979da8aa84b2251361588bbe28efd17613ee9a38"
                    + "80b93fb8f1f259589e5551ea4a30863736ddb60e378f149774ccae0441a629ee";
    private static final String C2S_KEYSTREAM_130_HEX =
            "5f261990956f019f444e178dd678cde3ef16fbd32646019fc437719a227095edcc"
                    + "6fc09b335ab77b6e26dd63ebba0071b441b024434e2456a4dcca642a9820552e"
                    + "f880d547ef2ebfaa1b3c2e57b5122cc180acde06378b9f11c57c89f2bc2e152a"
                    + "4b0957099e62b29816e137568f0e9d7e2d966b431be4fcdee754dfd28fbfbc6a"
                    + "c1";

    // Rust: c2s apply_incoming over "DXP1 1\n" then "DXU1 60 60 1000 0\n" sequentially.
    private static final String C2S_FACING_HEX = "1b7e49a1b55e0b";
    private static final String C2S_STATS_HEX = "db1c1b26ade048edd5df36cae3167621afce";

    // DXS3 header: "DXS3", w=1920, h=1080, fps=60, hostNowUs=123456789, note len 10, "NVENC HEVC".
    private static final String HEADER_PLAIN_HEX =
            "4458533380070000380400003c00000015cd5b07000000000a4e56454e432048455643";
    private static final String HEADER_S2C_HEX =
            "04fa407594a60cc5dcaf5081d91bb39f0216657228bfa383be6f4e555c8b76b847dcd7";

    // Touch: secret 00..1f, challenge nonce 0x11223344 (LE bytes 44 33 22 11).
    private static final String TOUCH_KEY_HEX =
            "75a63bdac31d8a3661fc127781c1e321c35db38f12fd8cd602d64ed8e9e0f0eb";
    private static final String TOUCH_KS_27_HEX =
            "f7fcede417420108bb86f3cfad32336ba089c5e708e18e72c1baeb";
    private static final String TOUCH_PLAIN_HEX =
            "016400c80000000000022c0190010000000003f401580200000000";
    private static final String TOUCH_CIPHER_HEX =
            "f698ed2c17420108bb84dfce3d33336ba089c61309b98c72c1baeb";
    private static final String TOUCH7_CIPHER_HEX =
            "18cb3a1163d37e36d633f80e21a21ed41117b4e1b6a1b9f383ded0";

    // RFC 8439 vectors (same as dx-core/src/crypto.rs tests).
    private static final String ZERO_KEY_KS_64_HEX =
            "76b8e0ada0f13d90405d6ae55386bd28bdd219b8a08ded1aa836efcc8b770dc7"
                    + "da41597c5157488d7724e03fb8d84a376a43b8f41518a11cc387b669b2ee6586";
    private static final String RFC_BLOCK_COUNTER1_HEX =
            "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4e"
                    + "d2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e";
    private static final String RFC_2_4_2_PLAINTEXT =
            "Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
    private static final String RFC_2_4_2_CIPHERTEXT_HEX =
            "6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0b"
                    + "f91b65c5524733ab8f593dabcd62b3571639d624e65152ab8f530c359f0861d8"
                    + "07ca0dbf500d6a6156a38e088a22b65e52bc514d16ccf806818ce91ab7793736"
                    + "5af90bbf74a35be6b40b8eedf2785e42874d";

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
        check(want.equals(got), name + (want.equals(got) ? "" : " (got " + got + " want " + want + ")"));
    }

    private interface Action {
        void run() throws Exception;
    }

    private static void expectThrows(Class<? extends Throwable> type, String name, Action action) {
        checks++;
        try {
            action.run();
            failed++;
            System.out.println("FAIL " + name + " (no exception thrown)");
        } catch (Throwable t) {
            if (!type.isInstance(t)) {
                failed++;
                System.out.println("FAIL " + name + " (got " + t + " want " + type.getSimpleName() + ")");
            }
        }
    }

    public static void main(String[] args) throws Exception {
        chacha20Tests();
        handshakeLineTests();
        sessionTests();
        uplinkTests();
        downlinkHeaderTests();
        touchTests();
        decryptStreamTests();
        randomTests();

        if (failed > 0) {
            System.out.println("SecureStreamTest: " + (checks - failed) + "/" + checks
                    + " passed, " + failed + " FAILED");
            System.exit(1);
        }
        System.out.println("SecureStreamTest: " + checks + "/" + checks + " passed");
    }

    // ------------------------------------------------------------------
    // ChaCha20
    // ------------------------------------------------------------------

    private static void chacha20Tests() {
        // RFC 8439 A.1: zero key, zero nonce, counter 0.
        byte[] zeros = new byte[64];
        new ChaCha20(new byte[32], new byte[12]).apply(zeros, 0, zeros.length);
        eq(hex(zeros), ZERO_KEY_KS_64_HEX, "ChaCha20 zero key/nonce block 0");

        // RFC 8439 2.3.2: key 00..1f, nonce 000000090000004a00000000; skip block 0, block 1.
        byte[] stream128 = new byte[128];
        ChaCha20 blockCipher = new ChaCha20(hexBytes(TOKEN_HEX),
                hexBytes("000000090000004a00000000"));
        blockCipher.apply(stream128, 0, stream128.length);
        eq(hex(Arrays.copyOfRange(stream128, 64, 128)), RFC_BLOCK_COUNTER1_HEX,
                "RFC 8439 block counter 1");

        // RFC 8439 2.4.2: plaintext with counter starting at 1 (discard first 64 bytes).
        byte[] plaintext = RFC_2_4_2_PLAINTEXT.getBytes(StandardCharsets.US_ASCII);
        check(plaintext.length == 114, "RFC 8439 2.4.2 plaintext length");
        ChaCha20 rfc = new ChaCha20(hexBytes(TOKEN_HEX),
                hexBytes("000000000000004a00000000"));
        byte[] discard = new byte[64];
        rfc.apply(discard, 0, discard.length);
        byte[] ciphertext = plaintext.clone();
        rfc.apply(ciphertext, 0, ciphertext.length);
        eq(hex(ciphertext), RFC_2_4_2_CIPHERTEXT_HEX, "RFC 8439 2.4.2 encryption vector");
        // Decrypting with a fresh cipher skips the same block and gets the plaintext back.
        ChaCha20 rfcDecrypt = new ChaCha20(hexBytes(TOKEN_HEX),
                hexBytes("000000000000004a00000000"));
        byte[] discard2 = new byte[64];
        rfcDecrypt.apply(discard2, 0, discard2.length);
        byte[] back = ciphertext.clone();
        rfcDecrypt.apply(back, 0, back.length);
        check(Arrays.equals(back, plaintext), "RFC 8439 2.4.2 round trip");

        // Chunked calls vs one call: 1/63/66/64/3/100/3 and other splits of 300 bytes.
        byte[] data = new byte[300];
        for (int i = 0; i < data.length; i++) {
            data[i] = (byte) (i * 7 + 3);
        }
        byte[] key = new byte[32];
        for (int i = 0; i < key.length; i++) {
            key[i] = (byte) (i * 5 + 1);
        }
        byte[] nonce = hexBytes("0102030405060708090a0b0c");
        byte[] whole = data.clone();
        new ChaCha20(key, nonce).apply(whole, 0, whole.length);

        int[] singleByte = new int[300];
        Arrays.fill(singleByte, 1);
        int[][] chunkings = {
                {300},
                {1, 63, 66, 64, 3, 100, 3},
                {64, 64, 64, 64, 44},
                singleByte,
                {7, 13, 17, 19, 23, 29, 31, 37, 41, 43, 40},
        };
        String[] chunkNames = {"one call", "1/63/66/64/3/100/3", "64-byte blocks",
                "single-byte calls", "mixed small chunks"};
        for (int c = 0; c < chunkings.length; c++) {
            ChaCha20 cipher = new ChaCha20(key, nonce);
            byte[] got = data.clone();
            int off = 0;
            for (int size : chunkings[c]) {
                cipher.apply(got, off, size);
                off += size;
            }
            check(off == data.length && Arrays.equals(got, whole),
                    "ChaCha20 chunking (" + chunkNames[c] + ") equals whole");
        }

        // apply(data, off, len) only touches [off, off+len).
        byte[] padded = new byte[350];
        Arrays.fill(padded, (byte) 0x5A);
        System.arraycopy(data, 0, padded, 25, data.length);
        new ChaCha20(key, nonce).apply(padded, 25, data.length);
        boolean prefixOk = true;
        boolean suffixOk = true;
        for (int i = 0; i < 25; i++) {
            prefixOk &= padded[i] == 0x5A;
        }
        for (int i = 25 + data.length; i < padded.length; i++) {
            suffixOk &= padded[i] == 0x5A;
        }
        check(prefixOk && suffixOk, "ChaCha20 apply respects off/len bounds");
        check(Arrays.equals(Arrays.copyOfRange(padded, 25, 25 + data.length), whole),
                "ChaCha20 apply at offset equals whole");

        // Constructor and bounds validation.
        expectThrows(IllegalArgumentException.class, "ChaCha20 rejects short key",
                () -> new ChaCha20(new byte[31], new byte[12]));
        expectThrows(IllegalArgumentException.class, "ChaCha20 rejects short nonce",
                () -> new ChaCha20(new byte[32], new byte[11]));
        expectThrows(IllegalArgumentException.class, "ChaCha20 rejects null key",
                () -> new ChaCha20(null, new byte[12]));
        expectThrows(IndexOutOfBoundsException.class, "ChaCha20 rejects bad range",
                () -> new ChaCha20(key, nonce).apply(new byte[10], 5, 6));
    }

    // ------------------------------------------------------------------
    // Handshake lines and reader
    // ------------------------------------------------------------------

    private static void handshakeLineTests() throws Exception {
        byte[] token = hexBytes(TOKEN_HEX);
        byte[] cn = hexBytes(CN_HEX);
        byte[] sn = hexBytes(SN_HEX);

        eq(SecureStream.clientHelloLine(144), "DXH2 144\n", "DXH2 line");
        eq(SecureStream.clientHelloLine(0), "DXH2 0\n", "DXH2 line zero hz");
        eq(SecureStream.clientNonceLine(cn), "DXA2 " + CN_HEX + "\n", "DXA2 line");
        eq(SecureStream.clientProofLine(token, cn, sn), "DXP2 " + PROOF_HEX + "\n",
                "DXP2 line");

        // First two client lines exactly as they appear on the wire.
        ByteArrayOutputStream first = new ByteArrayOutputStream();
        first.write(SecureStream.clientHelloLine(144).getBytes(StandardCharsets.US_ASCII));
        first.write(SecureStream.clientNonceLine(cn).getBytes(StandardCharsets.US_ASCII));
        eq(first.toString("US-ASCII"), "DXH2 144\nDXA2 " + CN_HEX + "\n",
                "v2 client hello + nonce wire lines");

        // Parsing the server nonce line: valid forms, optional CR/LF, strict lowercase hex.
        eq(hex(SecureStream.parseServerNonceLine("DXC2 " + SN_HEX)),
                SN_HEX, "parse DXC2 line");
        eq(hex(SecureStream.parseServerNonceLine("DXC2 " + SN_HEX + "\n")),
                SN_HEX, "parse DXC2 line with LF");
        eq(hex(SecureStream.parseServerNonceLine("DXC2 " + SN_HEX + "\r\n")),
                SN_HEX, "parse DXC2 line with CRLF");

        final String[] badLines = {
                null,
                "",
                "DXC2 ",
                "DXC1 " + SN_HEX,
                "DXC2 " + SN_HEX.substring(1),
                "DXC2 " + SN_HEX + "00",
                "DXC2 " + SN_HEX.toUpperCase(),
                "DXC2 " + SN_HEX.replace('b', 'g'),
                "DXC2" + SN_HEX,
                "DXC2 " + SN_HEX + " extra",
        };
        for (int i = 0; i < badLines.length; i++) {
            final String bad = badLines[i];
            expectThrows(IllegalArgumentException.class, "reject bad DXC2 line #" + i,
                    () -> SecureStream.parseServerNonceLine(bad));
        }
        expectThrows(IllegalArgumentException.class, "clientNonceLine rejects wrong length",
                () -> SecureStream.clientNonceLine(new byte[15]));
        expectThrows(IllegalArgumentException.class, "clientProof rejects short token",
                () -> SecureStream.clientProof(new byte[31], cn, sn));

        // readLine: stops at '\n', never reads past it.
        InputStream sticky = new ByteArrayInputStream(
                ("DXC2 " + SN_HEX + "\nLEFT").getBytes(StandardCharsets.US_ASCII));
        String line = SecureStream.readLine(sticky, SecureStream.MAX_LINE_BYTES);
        eq(line, "DXC2 " + SN_HEX, "readLine returns line without newline");
        byte[] rest = new byte[4];
        int got = 0;
        while (got < rest.length) {
            int n = sticky.read(rest, got, rest.length - got);
            if (n < 0) {
                break;
            }
            got += n;
        }
        eq(new String(rest, 0, got, StandardCharsets.US_ASCII), "LEFT",
                "readLine did not over-read past newline");

        // Same over a stream that hands out one byte per read(byte[],..).
        InputStream trickle = new TrickleStream(
                ("DXC2 " + SN_HEX + "\nTAIL\n").getBytes(StandardCharsets.US_ASCII), new int[] {1});
        eq(SecureStream.readLine(trickle, SecureStream.MAX_LINE_BYTES), "DXC2 " + SN_HEX,
                "readLine over trickle stream");
        eq(SecureStream.readLine(trickle, SecureStream.MAX_LINE_BYTES), "TAIL",
                "readLine leaves trailing bytes in the stream");

        // CRLF line and empty line handling.
        InputStream crlf = new ByteArrayInputStream("abc\r\ndef\n".getBytes(StandardCharsets.US_ASCII));
        eq(SecureStream.readLine(crlf, 128), "abc", "readLine strips CR");
        eq(SecureStream.readLine(crlf, 128), "def", "readLine second line");
        InputStream emptyLine = new ByteArrayInputStream("\n".getBytes(StandardCharsets.US_ASCII));
        eq(SecureStream.readLine(emptyLine, 128), "", "readLine empty line");

        // 128 bytes is allowed; 129 bytes fails.
        StringBuilder maxLine = new StringBuilder();
        for (int i = 0; i < 128; i++) {
            maxLine.append('a');
        }
        InputStream exact = new ByteArrayInputStream(
                (maxLine + "\n").getBytes(StandardCharsets.US_ASCII));
        eq(SecureStream.readLine(exact, SecureStream.MAX_LINE_BYTES), maxLine.toString(),
                "readLine accepts max 128 bytes");
        final InputStream tooLong = new ByteArrayInputStream(
                (maxLine + "a\n").getBytes(StandardCharsets.US_ASCII));
        expectThrows(IOException.class, "readLine rejects line longer than 128 bytes",
                () -> SecureStream.readLine(tooLong, SecureStream.MAX_LINE_BYTES));

        // EOF: clean EOF before any byte is EOFException; EOF mid-line is IOException.
        final InputStream empty = new ByteArrayInputStream(new byte[0]);
        expectThrows(EOFException.class, "readLine clean EOF throws EOFException",
                () -> SecureStream.readLine(empty, SecureStream.MAX_LINE_BYTES));
        final InputStream partial = new ByteArrayInputStream(
                "DXC2 abc".getBytes(StandardCharsets.US_ASCII));
        expectThrows(IOException.class, "readLine partial line throws IOException",
                () -> SecureStream.readLine(partial, SecureStream.MAX_LINE_BYTES));

        // Full client handshake transcript against the fixed Rust vector.
        ByteArrayInputStream serverReply = new ByteArrayInputStream(
                ("DXC2 " + SN_HEX + "\n").getBytes(StandardCharsets.US_ASCII));
        byte[] parsedSn = SecureStream.parseServerNonceLine(
                SecureStream.readLine(serverReply, SecureStream.MAX_LINE_BYTES));
        eq(hex(parsedSn), SN_HEX, "server nonce parsed from wire");
        eq(SecureStream.clientProofLine(token, cn, parsedSn), "DXP2 " + PROOF_HEX + "\n",
                "proof line from parsed server nonce matches Rust");
    }

    // ------------------------------------------------------------------
    // Key derivation, proof, both session directions
    // ------------------------------------------------------------------

    private static void sessionTests() {
        byte[] token = hexBytes(TOKEN_HEX);
        byte[] cn = hexBytes(CN_HEX);
        byte[] sn = hexBytes(SN_HEX);

        eq(hex(SecureStream.clientProof(token, cn, sn)), PROOF_HEX, "proof matches Rust");
        SecureStream.Session s = SecureStream.session(token, cn, sn);
        eq(hex(s.c2sKey), C2S_KEY_HEX, "c2s key matches Rust");
        eq(hex(s.s2cKey), S2C_KEY_HEX, "s2c key matches Rust");
        eq(hex(s.c2sNonce), C2S_NONCE_HEX, "c2s nonce matches Rust");
        eq(hex(s.s2cNonce), S2C_NONCE_HEX, "s2c nonce matches Rust");
        check(!Arrays.equals(s.c2sKey, s.s2cKey), "c2s and s2c keys differ");
        check(!Arrays.equals(s.c2sNonce, s.s2cNonce), "c2s and s2c nonces differ");

        // Direction check: Java outgoing = c2s, incoming = s2c.
        byte[] z130 = new byte[130];
        SecureStream.session(token, cn, sn).outgoing.apply(z130, 0, z130.length);
        eq(hex(z130), C2S_KEYSTREAM_130_HEX, "c2s keystream matches Rust apply_incoming");
        byte[] z96 = new byte[96];
        SecureStream.session(token, cn, sn).incoming.apply(z96, 0, z96.length);
        eq(hex(z96), S2C_KEYSTREAM_96_HEX, "s2c keystream matches Rust apply_outgoing");

        // Proof depends on token, client nonce and server nonce separately.
        byte[] otherToken = token.clone();
        otherToken[0] ^= 1;
        byte[] otherCn = cn.clone();
        otherCn[15] ^= 1;
        byte[] otherSn = sn.clone();
        otherSn[0] ^= 1;
        check(!hex(SecureStream.clientProof(otherToken, cn, sn)).equals(PROOF_HEX),
                "proof changes with token");
        check(!hex(SecureStream.clientProof(token, otherCn, sn)).equals(PROOF_HEX),
                "proof changes with client nonce");
        check(!hex(SecureStream.clientProof(token, cn, otherSn)).equals(PROOF_HEX),
                "proof changes with server nonce");
        check(!hex(SecureStream.clientProof(token, cn, otherSn)).equals(
                hex(SecureStream.clientProof(token, otherCn, sn))),
                "proof binds both nonces");

        // Round trip in both directions with fresh cipher states.
        byte[] msg = "DXv2 round trip payload 0123456789".getBytes(StandardCharsets.US_ASCII);
        byte[] c2sCt = msg.clone();
        SecureStream.session(token, cn, sn).outgoing.apply(c2sCt);
        byte[] c2sBack = c2sCt.clone();
        SecureStream.session(token, cn, sn).outgoing.apply(c2sBack);
        check(Arrays.equals(c2sBack, msg) && !Arrays.equals(c2sCt, msg),
                "c2s round trip");
        byte[] s2cCt = msg.clone();
        SecureStream.session(token, cn, sn).incoming.apply(s2cCt);
        byte[] s2cBack = s2cCt.clone();
        SecureStream.session(token, cn, sn).incoming.apply(s2cBack);
        check(Arrays.equals(s2cBack, msg) && !Arrays.equals(s2cCt, msg),
                "s2c round trip");
        check(!Arrays.equals(c2sCt, s2cCt), "the two directions use distinct streams");

        // A fresh session with a different nonce must not decrypt the old stream.
        check(!Arrays.equals(SecureStream.session(token, otherCn, sn).c2sKey, s.c2sKey),
                "session key binds client nonce");
        check(!Arrays.equals(SecureStream.session(token, cn, otherSn).s2cKey, s.s2cKey),
                "session key binds server nonce");

        expectThrows(IllegalArgumentException.class, "session rejects short token",
                () -> SecureStream.session(new byte[16], cn, sn));
        expectThrows(IllegalArgumentException.class, "session rejects short cn",
                () -> SecureStream.session(token, new byte[8], sn));
        expectThrows(IllegalArgumentException.class, "session rejects short sn",
                () -> SecureStream.session(token, cn, new byte[15]));

        // Hex helpers.
        eq(SecureStream.hex(new byte[] {0x0a, (byte) 0xff}), "0aff", "hex is lowercase");
        check(Arrays.equals(SecureStream.parseLowerHex("0aff", 2), new byte[] {0x0a, (byte) 0xff}),
                "parseLowerHex accepts lowercase");
        check(SecureStream.parseLowerHex("0AFF", 2) == null, "parseLowerHex rejects uppercase");
        check(SecureStream.parseLowerHex("0af", 2) == null, "parseLowerHex rejects short input");
        check(SecureStream.parseLowerHex(null, 2) == null, "parseLowerHex rejects null");
    }

    // ------------------------------------------------------------------
    // c2s uplink lines (facing, DXU1 / DXL1 / DXK1)
    // ------------------------------------------------------------------

    private static void uplinkTests() {
        byte[] token = hexBytes(TOKEN_HEX);
        byte[] cn = hexBytes(CN_HEX);
        byte[] sn = hexBytes(SN_HEX);

        SecureStream.Session s = SecureStream.session(token, cn, sn);
        byte[] facing = SecureStream.encryptLine(s.outgoing, "DXP1 1");
        eq(hex(facing), C2S_FACING_HEX, "encrypted facing line matches Rust");
        byte[] stats = SecureStream.encryptLine(s.outgoing, "DXU1 60 60 1000 0");
        eq(hex(stats), C2S_STATS_HEX, "encrypted stats line continues the c2s stream");

        // Multi-byte writes of the two lines equal single-byte writes of the same keystream.
        byte[] lines = "DXP1 1\nDXU1 60 60 1000 0\n".getBytes(StandardCharsets.US_ASCII);
        byte[] whole = lines.clone();
        SecureStream.session(token, cn, sn).outgoing.apply(whole, 0, whole.length);
        byte[] byByte = lines.clone();
        ChaCha20 oneByOne = SecureStream.session(token, cn, sn).outgoing;
        for (int i = 0; i < byByte.length; i++) {
            oneByOne.apply(byByte, i, 1);
        }
        check(Arrays.equals(whole, byByte), "multi-byte writes equal single-byte writes (c2s)");
        byte[] expected = new byte[facing.length + stats.length];
        System.arraycopy(facing, 0, expected, 0, facing.length);
        System.arraycopy(stats, 0, expected, facing.length, stats.length);
        check(Arrays.equals(whole, expected), "line-by-line writes equal combined wire bytes");

        // DXL1 / DXK1 lines use the same cipher (encryptLine helper does not reset state).
        SecureStream.Session s2 = SecureStream.session(token, cn, sn);
        byte[] a = SecureStream.encryptLine(s2.outgoing, "DXL1 hello");
        byte[] b = SecureStream.encryptLine(s2.outgoing, "DXK1");
        byte[] combined = "DXL1 hello\nDXK1\n".getBytes(StandardCharsets.US_ASCII);
        SecureStream.session(token, cn, sn).outgoing.apply(combined, 0, combined.length);
        byte[] got = new byte[a.length + b.length];
        System.arraycopy(a, 0, got, 0, a.length);
        System.arraycopy(b, 0, got, a.length, b.length);
        check(Arrays.equals(combined, got), "DXL1 + DXK1 encrypted lines have continuous stream");
        check(!new String(a, StandardCharsets.US_ASCII).contains("DXL1"),
                "uplink ciphertext hides the plaintext line");
    }

    // ------------------------------------------------------------------
    // Downlink DXS3 header decryption through DecryptInputStream
    // ------------------------------------------------------------------

    private static void downlinkHeaderTests() throws Exception {
        byte[] token = hexBytes(TOKEN_HEX);
        byte[] cn = hexBytes(CN_HEX);
        byte[] sn = hexBytes(SN_HEX);

        ByteBuffer hb = ByteBuffer.allocate(4 + 12 + 8 + 1 + 10).order(ByteOrder.LITTLE_ENDIAN);
        hb.put("DXS3".getBytes(StandardCharsets.US_ASCII));
        hb.putInt(1920);
        hb.putInt(1080);
        hb.putInt(60);
        hb.putLong(123456789L);
        hb.put((byte) 10);
        hb.put("NVENC HEVC".getBytes(StandardCharsets.US_ASCII));
        byte[] headerPlain = hb.array();
        eq(hex(headerPlain), HEADER_PLAIN_HEX, "DXS3 header plaintext layout");

        byte[] encryptedHeader = headerPlain.clone();
        SecureStream.session(token, cn, sn).incoming.apply(encryptedHeader);
        eq(hex(encryptedHeader), HEADER_S2C_HEX, "s2c header ciphertext matches Rust");
        check(Arrays.equals(encryptedHeader, hexBytes(HEADER_S2C_HEX)),
                "s2c header bytes equal Rust output");

        // Read the Rust-produced ciphertext through a fragmented socket mock.
        DecryptInputStream dec = new DecryptInputStream(
                new TrickleStream(hexBytes(HEADER_S2C_HEX), new int[] {5, 2, 64}),
                SecureStream.session(token, cn, sn).incoming);
        DataInputStream in = new DataInputStream(dec);
        byte[] magic = new byte[4];
        in.readFully(magic);
        eq(new String(magic, StandardCharsets.US_ASCII), "DXS3", "decrypted magic");
        eq("" + readIntLE(in), "1920", "decrypted width");
        eq("" + readIntLE(in), "1080", "decrypted height");
        eq("" + readIntLE(in), "60", "decrypted fps");
        eq("" + readLongLE(in), "123456789", "decrypted host timestamp");
        int noteLen = in.read();
        eq("" + noteLen, "10", "decrypted note length");
        byte[] noteBytes = new byte[noteLen];
        in.readFully(noteBytes);
        eq(new String(noteBytes, StandardCharsets.US_ASCII), "NVENC HEVC", "decrypted note");
        check(in.read() == -1, "header stream ends cleanly");

        // Plaintext must differ from ciphertext, and a random key must not decode it.
        check(!Arrays.equals(headerPlain, encryptedHeader), "header is not sent in clear");
        byte[] wrongSn = sn.clone();
        wrongSn[0] ^= 1;
        DecryptInputStream wrong = new DecryptInputStream(
                new ByteArrayInputStream(encryptedHeader),
                SecureStream.session(token, cn, wrongSn).incoming);
        byte[] wrongMagic = new byte[4];
        new DataInputStream(wrong).readFully(wrongMagic);
        check(!Arrays.equals(wrongMagic, "DXS3".getBytes(StandardCharsets.US_ASCII)),
                "wrong cipher state does not yield plaintext header");
    }

    // ------------------------------------------------------------------
    // Touch channel cipher
    // ------------------------------------------------------------------

    private static void touchTests() {
        byte[] secret = hexBytes(TOKEN_HEX);
        byte[] challenge = hexBytes("0701a0010044332211");
        byte[] nonce4 = TouchAuth.nonceFromChallenge(challenge, 0);
        eq(hex(nonce4), "44332211", "challenge nonce bytes are already little-endian");
        // nonce4 hex "44332211" equals Rust's 0x11223344u32.to_le_bytes().
        byte[] derivedKey = SecureStream.deriveKey(secret,
                "DXv2 touch c2s key".getBytes(StandardCharsets.US_ASCII), nonce4);
        String touchKeyHex = hex(derivedKey);
        eq(touchKeyHex, TOUCH_KEY_HEX, "touch key derivation matches Rust");
        check(!hex(SecureStream.deriveKey(secret,
                        "DXv2 touch c2s key".getBytes(StandardCharsets.US_ASCII),
                        hexBytes("44332212"))).equals(touchKeyHex),
                "touch key derivation binds the challenge nonce");

        byte[] ks = new byte[27];
        SecureStream.touchCipher(secret, nonce4).apply(ks, 0, ks.length);
        eq(hex(ks), TOUCH_KS_27_HEX, "touch keystream matches Rust touch_cipher");

        byte[] plain = hexBytes(TOUCH_PLAIN_HEX);
        check(plain.length == 27, "touch plaintext is 3 records of 9 bytes");

        byte[] ct = plain.clone();
        SecureStream.touchCipher(secret, nonce4).apply(ct, 0, ct.length);
        eq(hex(ct), TOUCH_CIPHER_HEX, "touch ciphertext matches Rust");

        // Chunked or single-byte encryption equals whole-buffer encryption.
        int[] sizes = {1, 3, 5, 2, 9, 7};
        byte[] chunked = plain.clone();
        ChaCha20 tc = SecureStream.touchCipher(secret, nonce4);
        int off = 0;
        for (int size : sizes) {
            tc.apply(chunked, off, size);
            off += size;
        }
        check(off == plain.length && Arrays.equals(chunked, ct),
                "touch cipher chunked equals whole");
        byte[] single = plain.clone();
        ChaCha20 tc1 = SecureStream.touchCipher(secret, nonce4);
        for (int i = 0; i < single.length; i++) {
            tc1.apply(single, i, 1);
        }
        eq(hex(single), TOUCH_CIPHER_HEX, "touch single-byte writes equal whole");

        // Round trip with a fresh cipher.
        byte[] back = ct.clone();
        SecureStream.touchCipher(secret, nonce4).apply(back, 0, back.length);
        check(Arrays.equals(back, plain), "touch cipher round trip");

        // Same vector with the [7u8; 32] secret from dx-input auth.rs tests.
        byte[] secret7 = new byte[32];
        Arrays.fill(secret7, (byte) 7);
        byte[] ct7 = plain.clone();
        SecureStream.touchCipher(secret7, nonce4).apply(ct7, 0, ct7.length);
        eq(hex(ct7), TOUCH7_CIPHER_HEX, "touch cipher [7;32] secret matches Rust");

        // The 36-byte response stays plaintext and the nonce comes from the challenge.
        byte[] response = TouchAuth.responseRecords(secret, nonce4);
        check(response.length == 36 && (response[0] & 0xFF) == TouchAuth.AUTH_ACTION,
                "touch response is still the plaintext 36-byte auth record set");

        expectThrows(IllegalArgumentException.class, "touchCipher rejects null secret",
                () -> SecureStream.touchCipher(null, nonce4));
        expectThrows(IllegalArgumentException.class, "touchCipher rejects empty secret",
                () -> SecureStream.touchCipher(new byte[0], nonce4));
        expectThrows(IllegalArgumentException.class, "touchCipher rejects wrong nonce length",
                () -> SecureStream.touchCipher(secret, new byte[3]));
    }

    // ------------------------------------------------------------------
    // DecryptInputStream
    // ------------------------------------------------------------------

    private static void decryptStreamTests() throws Exception {
        byte[] token = hexBytes(TOKEN_HEX);
        byte[] cn = hexBytes(CN_HEX);
        byte[] sn = hexBytes(SN_HEX);

        // 20 000 bytes exercises several 8 KB buffer fills.
        byte[] plain = new byte[20000];
        for (int i = 0; i < plain.length; i++) {
            plain[i] = (byte) (i * 31 + 7);
        }
        byte[] cipher = plain.clone();
        SecureStream.session(token, cn, sn).incoming.apply(cipher, 0, cipher.length);

        // Whole-buffer read through a stream that hands out tiny fragments.
        int[] fragments = {3, 1, 8189, 2, 777, 4096};
        DecryptInputStream small = new DecryptInputStream(
                new TrickleStream(cipher, fragments), SecureStream.session(token, cn, sn).incoming);
        byte[] outSmall = new byte[plain.length];
        int got = 0;
        while (got < outSmall.length) {
            int want = Math.min(997, outSmall.length - got);
            int n = small.read(outSmall, got, want);
            if (n < 0) {
                break;
            }
            got += n;
        }
        check(got == plain.length && Arrays.equals(outSmall, plain),
                "DecryptInputStream small read(byte[]) matches plaintext");
        check(small.read() == -1, "DecryptInputStream returns -1 at EOF");
        check(small.read(outSmall, 0, 10) == -1, "DecryptInputStream byte[] read stays -1 at EOF");
        check(small.read(new byte[10], 0, 0) == 0, "DecryptInputStream zero-length read returns 0");
        check(small.available() == 0, "DecryptInputStream available is 0 at EOF");

        // Single-byte read() only.
        DecryptInputStream one = new DecryptInputStream(
                new TrickleStream(cipher, new int[] {1, 2, 5, 8192}),
                SecureStream.session(token, cn, sn).incoming);
        ByteArrayOutputStream outOne = new ByteArrayOutputStream();
        int b;
        while ((b = one.read()) != -1) {
            outOne.write(b);
        }
        check(Arrays.equals(outOne.toByteArray(), plain),
                "DecryptInputStream single-byte read() matches plaintext");
        check(one.read() == -1, "single-byte read() stays -1 at EOF");

        // DataInputStream.readFully over one big request, with available() semantics.
        DecryptInputStream big = new DecryptInputStream(
                new TrickleStream(cipher, new int[] {500, 3000, 8192}),
                SecureStream.session(token, cn, sn).incoming);
        byte[] outBig = new byte[plain.length];
        new DataInputStream(big).readFully(outBig);
        check(Arrays.equals(outBig, plain), "DataInputStream.readFully over DecryptInputStream");
        check(big.read() == -1, "big read hits EOF");

        // Plain ByteArrayInputStream also works (no fragmentation).
        DecryptInputStream direct = new DecryptInputStream(
                new ByteArrayInputStream(cipher), SecureStream.session(token, cn, sn).incoming);
        byte[] outDirect = new byte[plain.length];
        new DataInputStream(direct).readFully(outDirect);
        check(Arrays.equals(outDirect, plain), "DecryptInputStream over plain input stream");

        // available() reports only plaintext already decrypted (<= buffer).
        DecryptInputStream avail = new DecryptInputStream(
                new ByteArrayInputStream(cipher), SecureStream.session(token, cn, sn).incoming);
        avail.read();
        int av = avail.available();
        check(av > 0 && av <= 8192, "available() reports buffered plaintext only");

        expectThrows(NullPointerException.class, "DecryptInputStream rejects null stream",
                () -> new DecryptInputStream(null, SecureStream.session(token, cn, sn).incoming));
        expectThrows(NullPointerException.class, "DecryptInputStream rejects null cipher",
                () -> new DecryptInputStream(new ByteArrayInputStream(cipher), null));
    }

    // ------------------------------------------------------------------
    // Random nonce helper
    // ------------------------------------------------------------------

    private static void randomTests() {
        byte[] a = SecureStream.randomNonce();
        byte[] b = SecureStream.randomNonce();
        check(a.length == 16 && b.length == 16, "randomNonce returns 16 bytes");
        check(!Arrays.equals(a, b), "two randomNonces differ");
        boolean allZero = true;
        for (byte x : a) {
            if (x != 0) {
                allZero = false;
            }
        }
        check(!allZero, "randomNonce is not all zero");
        a[0] ^= 0xFF;
        check(!Arrays.equals(a, b), "randomNonce arrays are independent instances");
    }

    // ------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------

    private static int readIntLE(DataInputStream in) throws IOException {
        int b0 = in.read();
        int b1 = in.read();
        int b2 = in.read();
        int b3 = in.read();
        if ((b0 | b1 | b2 | b3) < 0) {
            throw new EOFException("short int");
        }
        return b0 | (b1 << 8) | (b2 << 16) | (b3 << 24);
    }

    private static long readLongLE(DataInputStream in) throws IOException {
        long v = 0;
        for (int i = 0; i < 8; i++) {
            int b = in.read();
            if (b < 0) {
                throw new EOFException("short long");
            }
            v |= ((long) b) << (i * 8);
        }
        return v;
    }

    private static byte[] hexBytes(String s) {
        byte[] out = new byte[s.length() / 2];
        for (int i = 0; i < out.length; i++) {
            out[i] = (byte) Integer.parseInt(s.substring(i * 2, i * 2 + 2), 16);
        }
        return out;
    }

    private static String hex(byte[] bytes) {
        return TouchAuth.hex(bytes);
    }

    /** Socket mock: serves bytes in scripted fragment sizes and one byte per read(). */
    private static final class TrickleStream extends InputStream {
        private final byte[] data;
        private final int[] sizes;
        private int pos;
        private int call;

        TrickleStream(byte[] data, int[] sizes) {
            this.data = data;
            this.sizes = sizes;
        }

        @Override
        public int read() {
            if (pos >= data.length) {
                return -1;
            }
            return data[pos++] & 0xFF;
        }

        @Override
        public int read(byte[] b, int off, int len) {
            if (len == 0) {
                return 0;
            }
            if (pos >= data.length) {
                return -1;
            }
            int want = sizes[call % sizes.length];
            call++;
            int n = Math.min(Math.min(want, len), data.length - pos);
            System.arraycopy(data, pos, b, off, n);
            pos += n;
            return n;
        }
    }
}
