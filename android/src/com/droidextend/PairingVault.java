package com.droidextend;

import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Log;

import java.nio.charset.StandardCharsets;
import java.security.Key;
import java.security.KeyStore;
import java.util.Arrays;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/**
 * 已配对电脑无线访问令牌的 Android Keystore 静态加密。
 *
 * 密钥：AndroidKeyStore 中不可导出、不要求用户认证的 AES-256-GCM 密钥，别名固定；
 * 加密时由系统生成随机 12 字节 IV。文本格式见 {@link PairingVaultCodec}：
 * enc:v1:&lt;Base64(IV‖密文+标签)&gt;。不依赖 Android 的格式处理都在
 * PairingVaultCodec 里，便于桌面 JVM 测试直接调用。
 */
public final class PairingVault {

    private static final String TAG = "DroidExtend";
    private static final String KEYSTORE = "AndroidKeyStore";
    /** 密钥别名：所有 v1 密文令牌共用这一把密钥。 */
    private static final String ALIAS = "droidextend.pairing.v1";
    private static final String TRANSFORMATION = "AES/GCM/NoPadding";
    private static final int KEY_SIZE_BITS = 256;
    private static final int TAG_BITS = PairingVaultCodec.TAG_LEN * 8;

    private PairingVault() {
    }

    /**
     * 加密 64 位小写 hex 令牌，返回 enc:v1:...。
     * 明文非法、Keystore 不可用或加密失败都返回 null；调用方必须据此拒绝写入明文。
     */
    public static String encryptToken(String tokenHex) {
        if (!PairingVaultCodec.isLegacyPlaintextToken(tokenHex)) {
            return null;
        }
        try {
            SecretKey key = getOrCreateKey();
            Cipher cipher = Cipher.getInstance(TRANSFORMATION);
            // 不传 IV：让 Android Keystore 为每次加密生成随机 IV。
            cipher.init(Cipher.ENCRYPT_MODE, key);
            byte[] iv = cipher.getIV();
            if (iv == null || iv.length != PairingVaultCodec.IV_LEN) {
                return null;
            }
            byte[] plain = tokenHex.getBytes(StandardCharsets.US_ASCII);
            try {
                byte[] ciphertext = cipher.doFinal(plain);
                return PairingVaultCodec.seal(iv, ciphertext);
            } finally {
                Arrays.fill(plain, (byte) 0);
            }
        } catch (Throwable e) {
            // 只记录异常类型，绝不记录令牌内容。
            Log.w(TAG, "pairing vault: encrypt failed: " + e.getClass().getSimpleName());
            return null;
        }
    }

    /**
     * 解密 enc:v1:... 并校验结果是 64 位小写 hex 令牌。
     * 密文格式坏、密钥丢失/失效、认证失败或明文格式不对都返回 null。
     */
    public static String decryptToken(String encoded) {
        byte[] blob = PairingVaultCodec.open(encoded);
        if (blob == null) {
            return null;
        }
        try {
            SecretKey key = loadKey();
            if (key == null) {
                return null;
            }
            byte[] iv = PairingVaultCodec.ivOf(blob);
            byte[] ciphertext = PairingVaultCodec.ciphertextOf(blob);
            if (iv == null || ciphertext == null) {
                return null;
            }
            Cipher cipher = Cipher.getInstance(TRANSFORMATION);
            cipher.init(Cipher.DECRYPT_MODE, key, new GCMParameterSpec(TAG_BITS, iv));
            byte[] plain = cipher.doFinal(ciphertext);
            try {
                String token = new String(plain, StandardCharsets.US_ASCII);
                return PairingVaultCodec.isLegacyPlaintextToken(token) ? token : null;
            } finally {
                Arrays.fill(plain, (byte) 0);
            }
        } catch (Throwable e) {
            // 只记录异常类型，绝不记录令牌或密文内容。
            Log.w(TAG, "pairing vault: decrypt failed: " + e.getClass().getSimpleName());
            return null;
        }
    }

    /** 取已有密钥；不存在时生成不可导出、不要求用户认证的 AES-256-GCM 密钥。 */
    private static synchronized SecretKey getOrCreateKey() throws Exception {
        KeyStore ks = KeyStore.getInstance(KEYSTORE);
        ks.load(null);
        if (ks.containsAlias(ALIAS)) {
            return requireSecretKey(ks.getKey(ALIAS, null));
        }
        KeyGenerator kg = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE);
        KeyGenParameterSpec spec = new KeyGenParameterSpec.Builder(ALIAS,
                KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(KEY_SIZE_BITS)
                .setRandomizedEncryptionRequired(true)
                .setUserAuthenticationRequired(false)
                .build();
        kg.init(spec);
        return requireSecretKey(kg.generateKey());
    }

    /** 只读取已有密钥；密钥不存在返回 null（解密失败时不新建密钥）。 */
    private static SecretKey loadKey() throws Exception {
        KeyStore ks = KeyStore.getInstance(KEYSTORE);
        ks.load(null);
        Key key = ks.getKey(ALIAS, null);
        return key instanceof SecretKey ? (SecretKey) key : null;
    }

    private static SecretKey requireSecretKey(Key key) {
        if (key instanceof SecretKey) {
            return (SecretKey) key;
        }
        throw new IllegalStateException("pairing key alias is not a secret key");
    }
}
