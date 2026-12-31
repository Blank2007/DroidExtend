package com.droidextend;

import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Base64;

import javax.crypto.AEADBadTagException;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** Plain-JVM checks for PairingVaultCodec (the Android-free part of the pairing vault). */
public final class PairingVaultTest {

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

    public static void main(String[] args) throws Exception {
        String token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

        // --- 常量与明文识别 ---
        eq(PairingVaultCodec.PREFIX, "enc:v1:", "prefix constant");
        check(PairingVaultCodec.isLegacyPlaintextToken(token), "64 lower hex is legacy plaintext");
        check(!PairingVaultCodec.isLegacyPlaintextToken(token.toUpperCase()), "uppercase hex is not plaintext");
        check(!PairingVaultCodec.isLegacyPlaintextToken(token.substring(0, 63)), "63 chars rejected");
        check(!PairingVaultCodec.isLegacyPlaintextToken(token + "0"), "65 chars rejected");
        check(!PairingVaultCodec.isLegacyPlaintextToken("g" + token.substring(1)), "non-hex rejected");
        check(!PairingVaultCodec.isLegacyPlaintextToken(null), "null not plaintext");
        check(!PairingVaultCodec.isLegacyPlaintextToken(""), "empty not plaintext");
        check(!PairingVaultCodec.isLegacyPlaintextToken("enc:v1:AAAA"), "encrypted text not plaintext");
        check(PairingVaultCodec.isEncryptedToken("enc:v1:AAAA"), "prefix recognized");
        check(!PairingVaultCodec.isEncryptedToken("enc:v2:AAAA"), "wrong version rejected");
        check(!PairingVaultCodec.isEncryptedToken(token), "plaintext not encrypted token");
        check(!PairingVaultCodec.isEncryptedToken(null), "null not encrypted token");
        check(!PairingVaultCodec.isEncryptedToken(""), "empty not encrypted token");
        check(!PairingVaultCodec.isEncryptedToken(" enc:v1:AAAA"), "leading space not prefix");
        check(PairingVaultCodec.isLowerHex("0123456789abcdef", 16), "isLowerHex accepts");
        check(!PairingVaultCodec.isLowerHex("0123456789ABCDEF", 16), "isLowerHex rejects upper");

        // --- 封包/拆包往返 ---
        byte[] iv = new byte[12];
        for (int i = 0; i < iv.length; i++) {
            iv[i] = (byte) i;
        }
        byte[] ct = new byte[80];
        for (int i = 0; i < ct.length; i++) {
            ct[i] = (byte) (0xA5 ^ i);
        }
        byte[] blobWant = concat(iv, ct);
        String sealed = PairingVaultCodec.seal(iv, ct);
        eq(sealed, PairingVaultCodec.PREFIX + Base64.getEncoder().encodeToString(blobWant), "seal format");
        byte[] blob = PairingVaultCodec.open(sealed);
        check(blob != null && Arrays.equals(blob, blobWant), "open round trip");
        check(blob != null && Arrays.equals(PairingVaultCodec.ivOf(blob), iv), "split iv");
        check(blob != null && Arrays.equals(PairingVaultCodec.ciphertextOf(blob), ct), "split ciphertext");
        check(Arrays.equals(PairingVaultCodec.ivOf(blobWant), iv), "ivOf direct blob");
        check(Arrays.equals(PairingVaultCodec.ciphertextOf(blobWant), ct), "ciphertextOf direct blob");

        // 最短合法长度 12+16。
        byte[] minBlob = new byte[PairingVaultCodec.IV_LEN + PairingVaultCodec.TAG_LEN];
        String minSealed = PairingVaultCodec.PREFIX + Base64.getEncoder().encodeToString(minBlob);
        check(PairingVaultCodec.open(minSealed) != null, "min 28-byte blob accepted");
        check(PairingVaultCodec.seal(new byte[12], new byte[16]) != null, "min ciphertext accepted");

        // seal 输入校验。
        check(PairingVaultCodec.seal(null, ct) == null, "seal null iv rejected");
        check(PairingVaultCodec.seal(iv, null) == null, "seal null ciphertext rejected");
        check(PairingVaultCodec.seal(new byte[11], ct) == null, "seal 11-byte iv rejected");
        check(PairingVaultCodec.seal(new byte[13], ct) == null, "seal 13-byte iv rejected");
        check(PairingVaultCodec.seal(iv, new byte[15]) == null, "seal short ciphertext rejected");

        // 非法前缀。
        check(PairingVaultCodec.open(null) == null, "open null rejected");
        check(PairingVaultCodec.open("") == null, "open empty rejected");
        check(PairingVaultCodec.open(token) == null, "open plaintext rejected");
        check(PairingVaultCodec.open("enc:v2:AAAA") == null, "open wrong version rejected");
        check(PairingVaultCodec.open("v1:" + Base64.getEncoder().encodeToString(blobWant)) == null,
                "open missing enc prefix rejected");
        check(PairingVaultCodec.open("enc:v1:") == null, "open empty payload rejected");
        check(PairingVaultCodec.open("enc:v1:AAAA") == null, "open truncated blob rejected");

        // 坏 Base64。
        check(PairingVaultCodec.open("enc:v1:!!!!") == null, "bad base64 chars rejected");
        check(PairingVaultCodec.open("enc:v1:AAAA AAAA") == null, "base64 whitespace rejected");
        check(PairingVaultCodec.open("enc:v1:AAA\nAAAA") == null, "base64 newline rejected");
        check(PairingVaultCodec.open("enc:v1:AAAA-___") == null, "url-safe base64 rejected");
        check(PairingVaultCodec.open("enc:v1:A") == null, "single base64 char rejected");
        check(PairingVaultCodec.open(minSealed + "\n") == null, "trailing newline rejected");
        check(PairingVaultCodec.open(minSealed + " ") == null, "trailing space rejected");

        // 过短：27 字节（12+16-1）被拒绝。
        byte[] shortBlob = new byte[27];
        check(PairingVaultCodec.open(PairingVaultCodec.PREFIX
                + Base64.getEncoder().encodeToString(shortBlob)) == null, "27-byte blob rejected");
        check(PairingVaultCodec.ivOf(shortBlob) == null, "ivOf short blob rejected");
        check(PairingVaultCodec.ciphertextOf(shortBlob) == null, "ciphertextOf short blob rejected");
        check(PairingVaultCodec.ivOf(null) == null, "ivOf null rejected");
        check(PairingVaultCodec.ciphertextOf(null) == null, "ciphertextOf null rejected");

        // --- 用 JDK 的 AES-GCM 模拟生产加解密往返 ---
        KeyGenerator kg = KeyGenerator.getInstance("AES");
        kg.init(256);
        SecretKey key = kg.generateKey();
        Cipher enc = Cipher.getInstance("AES/GCM/NoPadding");
        enc.init(Cipher.ENCRYPT_MODE, key);
        byte[] realIv = enc.getIV();
        check(realIv != null && realIv.length == 12, "jdk gcm iv is 12 bytes");
        byte[] realCt = enc.doFinal(token.getBytes(StandardCharsets.US_ASCII));
        String realSealed = PairingVaultCodec.seal(realIv, realCt);
        check(realSealed != null && realSealed.startsWith("enc:v1:"), "jdk sealed format");
        check(realSealed != null && !realSealed.contains(token), "jdk sealed hides token");
        eq(jdkDecrypt(key, realSealed), token, "jdk gcm round trip");
        check(PairingVaultCodec.isLegacyPlaintextToken(jdkDecrypt(key, realSealed)),
                "round trip plaintext valid");

        // 同一令牌两次加密的 IV 与密文都不同（系统随机 IV）。
        Cipher enc2 = Cipher.getInstance("AES/GCM/NoPadding");
        enc2.init(Cipher.ENCRYPT_MODE, key);
        String realSealed2 = PairingVaultCodec.seal(enc2.getIV(),
                enc2.doFinal(token.getBytes(StandardCharsets.US_ASCII)));
        check(realSealed2 != null && !realSealed2.equals(realSealed),
                "random iv yields different sealed text");
        eq(jdkDecrypt(key, realSealed2), token, "second sealed round trip");

        // 认证失败：换密钥、篡改密文、篡改 IV。
        KeyGenerator kg2 = KeyGenerator.getInstance("AES");
        kg2.init(256);
        SecretKey wrongKey = kg2.generateKey();
        check(failsAuthDecrypt(wrongKey, realSealed), "wrong key fails gcm auth");
        byte[] goodBlob = PairingVaultCodec.open(realSealed);
        byte[] tamperedCt = goodBlob.clone();
        tamperedCt[tamperedCt.length - 1] ^= 1;
        check(failsAuthDecrypt(key, PairingVaultCodec.seal(
                Arrays.copyOfRange(tamperedCt, 0, 12),
                Arrays.copyOfRange(tamperedCt, 12, tamperedCt.length))),
                "tampered ciphertext fails auth");
        byte[] tamperedIv = goodBlob.clone();
        tamperedIv[0] ^= 1;
        check(failsAuthDecrypt(key, PairingVaultCodec.seal(
                Arrays.copyOfRange(tamperedIv, 0, 12),
                Arrays.copyOfRange(tamperedIv, 12, tamperedIv.length))),
                "tampered iv fails auth");

        // 解密结果必须正好是 64 位小写 hex 令牌。
        check(jdkDecryptOrNull(key, sealWithJdk(key, "zz" + token.substring(2))) == null,
                "non-hex plaintext rejected");
        check(jdkDecryptOrNull(key, sealWithJdk(key, token.toUpperCase())) == null,
                "uppercase plaintext rejected");
        check(jdkDecryptOrNull(key, sealWithJdk(key, token.substring(0, 63))) == null,
                "63-char plaintext rejected");
        check(jdkDecryptOrNull(key, sealWithJdk(key, token + "0")) == null,
                "65-char plaintext rejected");

        if (failed > 0) {
            System.out.println("PairingVaultTest: " + (checks - failed) + "/" + checks
                    + " passed, " + failed + " FAILED");
            System.exit(1);
        }
        System.out.println("PairingVaultTest: " + checks + "/" + checks + " passed");
    }

    private static String sealWithJdk(SecretKey key, String plain) throws Exception {
        Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.ENCRYPT_MODE, key);
        return PairingVaultCodec.seal(c.getIV(), c.doFinal(plain.getBytes(StandardCharsets.US_ASCII)));
    }

    private static String jdkDecrypt(SecretKey key, String sealed) throws Exception {
        byte[] blob = PairingVaultCodec.open(sealed);
        byte[] iv = PairingVaultCodec.ivOf(blob);
        byte[] ct = PairingVaultCodec.ciphertextOf(blob);
        Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.DECRYPT_MODE, key, new GCMParameterSpec(128, iv));
        return new String(c.doFinal(ct), StandardCharsets.US_ASCII);
    }

    /** 模拟 PairingVault.decryptToken 的校验：解密异常或明文不是合法令牌都返回 null。 */
    private static String jdkDecryptOrNull(SecretKey key, String sealed) {
        try {
            String token = jdkDecrypt(key, sealed);
            return PairingVaultCodec.isLegacyPlaintextToken(token) ? token : null;
        } catch (Exception e) {
            return null;
        }
    }

    private static boolean failsAuthDecrypt(SecretKey key, String sealed) {
        try {
            jdkDecrypt(key, sealed);
            return false;
        } catch (AEADBadTagException e) {
            return true;
        } catch (Exception e) {
            return false;
        }
    }

    private static byte[] concat(byte[] a, byte[] b) {
        byte[] out = new byte[a.length + b.length];
        System.arraycopy(a, 0, out, 0, a.length);
        System.arraycopy(b, 0, out, a.length, b.length);
        return out;
    }
}
