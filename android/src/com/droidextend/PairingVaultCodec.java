package com.droidextend;

import java.util.Arrays;
import java.util.Base64;

/**
 * 配对令牌密文格式的纯 Java 部分（不依赖 android.*，可在桌面 JVM 上单测）。
 *
 * 存储格式：enc:v1:&lt;标准 Base64（不换行）&gt;，Base64 解码后为
 * IV（12 字节）‖ AES-256-GCM 密文（末尾 16 字节为认证标签）。
 * 明文令牌必须是 64 位小写 hex。
 */
public final class PairingVaultCodec {

    /** 密文文本前缀与版本。 */
    public static final String PREFIX = "enc:v1:";
    /** GCM 推荐的 96 位 IV 长度。 */
    public static final int IV_LEN = 12;
    /** GCM 128 位认证标签长度。 */
    public static final int TAG_LEN = 16;
    /** IV‖密文（含标签）的最小长度。 */
    public static final int MIN_BLOB_LEN = IV_LEN + TAG_LEN;
    /** 无线访问令牌的明文长度（64 位小写 hex）。 */
    public static final int TOKEN_HEX_LEN = 64;

    private PairingVaultCodec() {
    }

    /** 判断 s 是否正好是 len 位小写 hex（0-9a-f）。 */
    public static boolean isLowerHex(String s, int len) {
        if (s == null || s.length() != len) {
            return false;
        }
        for (int i = 0; i < len; i++) {
            char c = s.charAt(i);
            boolean digit = c >= '0' && c <= '9';
            boolean lower = c >= 'a' && c <= 'f';
            if (!digit && !lower) {
                return false;
            }
        }
        return true;
    }

    /** 是否是没有加密的旧版明文令牌（正好 64 位小写 hex）。 */
    public static boolean isLegacyPlaintextToken(String token) {
        return isLowerHex(token, TOKEN_HEX_LEN);
    }

    /** 是否带 enc:v1: 前缀（只判断前缀，不保证 Base64 与长度合法）。 */
    public static boolean isEncryptedToken(String token) {
        return token != null && token.startsWith(PREFIX);
    }

    /**
     * 把 IV 与密文（含标签）拼成 enc:v1:&lt;Base64&gt;。
     * IV 必须 12 字节、密文至少 16 字节；输入非法返回 null。
     */
    public static String seal(byte[] iv, byte[] ciphertextWithTag) {
        if (iv == null || ciphertextWithTag == null
                || iv.length != IV_LEN || ciphertextWithTag.length < TAG_LEN) {
            return null;
        }
        byte[] blob = new byte[iv.length + ciphertextWithTag.length];
        System.arraycopy(iv, 0, blob, 0, iv.length);
        System.arraycopy(ciphertextWithTag, 0, blob, iv.length, ciphertextWithTag.length);
        return PREFIX + Base64.getEncoder().encodeToString(blob);
    }

    /**
     * 校验前缀与 Base64 并拆出 IV‖密文。
     * 前缀不对、Base64 非法或长度不足 12+16 字节时返回 null。
     */
    public static byte[] open(String value) {
        if (value == null || !value.startsWith(PREFIX)) {
            return null;
        }
        String b64 = value.substring(PREFIX.length());
        if (b64.isEmpty()) {
            return null;
        }
        byte[] blob;
        try {
            blob = Base64.getDecoder().decode(b64);
        } catch (IllegalArgumentException e) {
            return null;
        }
        if (blob.length < MIN_BLOB_LEN) {
            return null;
        }
        return blob;
    }

    /** 取 blob 前 12 字节 IV；blob 非法返回 null。 */
    public static byte[] ivOf(byte[] blob) {
        if (blob == null || blob.length < MIN_BLOB_LEN) {
            return null;
        }
        return Arrays.copyOfRange(blob, 0, IV_LEN);
    }

    /** 取 blob 中 IV 之后的密文与标签；blob 非法返回 null。 */
    public static byte[] ciphertextOf(byte[] blob) {
        if (blob == null || blob.length < MIN_BLOB_LEN) {
            return null;
        }
        return Arrays.copyOfRange(blob, IV_LEN, blob.length);
    }
}
