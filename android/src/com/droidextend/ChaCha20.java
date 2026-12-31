package com.droidextend;

/**
 * RFC 8439 ChaCha20 stream cipher (pure Java).
 *
 * <p>Counter starts at 0, a 64-byte block is produced per counter and the
 * keystream is continuous across any number of {@link #apply} calls, so
 * encrypting in one chunk or in many small chunks gives identical bytes.
 * Matches {@code dx_core::crypto::ChaCha20} on the host byte for byte.
 * Not thread-safe: one instance is used by one connection direction at a time.
 */
public final class ChaCha20 {

    private static final int[] CONSTANTS = {
            0x61707865, 0x3320646e, 0x79622d32, 0x6b206574
    };

    private final int[] keyWords = new int[8];
    private final int[] nonceWords = new int[3];
    private int counter;
    /** Current keystream block, kept only to XOR against partial-block calls. */
    private final byte[] stream = new byte[64];
    private int streamPos = 64;

    /**
     * Creates a cipher with key (32 bytes) and nonce (12 bytes), counter 0.
     */
    public ChaCha20(byte[] key32, byte[] nonce12) {
        if (key32 == null || key32.length != 32) {
            throw new IllegalArgumentException("ChaCha20 key must be 32 bytes");
        }
        if (nonce12 == null || nonce12.length != 12) {
            throw new IllegalArgumentException("ChaCha20 nonce must be 12 bytes");
        }
        for (int i = 0; i < 8; i++) {
            keyWords[i] = le32(key32, i * 4);
        }
        for (int i = 0; i < 3; i++) {
            nonceWords[i] = le32(nonce12, i * 4);
        }
        counter = 0;
        streamPos = 64;
    }

    /** XORs the keystream over {@code data[off .. off+len)} in place. */
    public void apply(byte[] data, int off, int len) {
        if (data == null) {
            throw new NullPointerException("data");
        }
        if (off < 0 || len < 0 || off > data.length - len) {
            throw new IndexOutOfBoundsException(
                    "off=" + off + " len=" + len + " data.length=" + data.length);
        }
        int end = off + len;
        int i = off;
        while (i < end) {
            if (streamPos == 64) {
                generateBlock();
            }
            int take = Math.min(end - i, 64 - streamPos);
            for (int j = 0; j < take; j++) {
                data[i + j] ^= stream[streamPos + j];
            }
            i += take;
            streamPos += take;
        }
    }

    /** Convenience overload: XORs the keystream over the whole array. */
    public void apply(byte[] data) {
        apply(data, 0, data.length);
    }

    private void generateBlock() {
        int[] s = new int[16];
        s[0] = CONSTANTS[0];
        s[1] = CONSTANTS[1];
        s[2] = CONSTANTS[2];
        s[3] = CONSTANTS[3];
        System.arraycopy(keyWords, 0, s, 4, 8);
        s[12] = counter;
        s[13] = nonceWords[0];
        s[14] = nonceWords[1];
        s[15] = nonceWords[2];

        int[] x = s.clone();
        for (int i = 0; i < 10; i++) {
            quarterRound(x, 0, 4, 8, 12);
            quarterRound(x, 1, 5, 9, 13);
            quarterRound(x, 2, 6, 10, 14);
            quarterRound(x, 3, 7, 11, 15);
            quarterRound(x, 0, 5, 10, 15);
            quarterRound(x, 1, 6, 11, 12);
            quarterRound(x, 2, 7, 8, 13);
            quarterRound(x, 3, 4, 9, 14);
        }
        for (int i = 0; i < 16; i++) {
            int v = x[i] + s[i];
            int o = i * 4;
            stream[o] = (byte) v;
            stream[o + 1] = (byte) (v >>> 8);
            stream[o + 2] = (byte) (v >>> 16);
            stream[o + 3] = (byte) (v >>> 24);
        }
        counter++;
        streamPos = 0;
    }

    private static void quarterRound(int[] x, int a, int b, int c, int d) {
        x[a] += x[b];
        x[d] ^= x[a];
        x[d] = Integer.rotateLeft(x[d], 16);
        x[c] += x[d];
        x[b] ^= x[c];
        x[b] = Integer.rotateLeft(x[b], 12);
        x[a] += x[b];
        x[d] ^= x[a];
        x[d] = Integer.rotateLeft(x[d], 8);
        x[c] += x[d];
        x[b] ^= x[c];
        x[b] = Integer.rotateLeft(x[b], 7);
    }

    private static int le32(byte[] b, int off) {
        return (b[off] & 0xFF)
                | ((b[off + 1] & 0xFF) << 8)
                | ((b[off + 2] & 0xFF) << 16)
                | ((b[off + 3] & 0xFF) << 24);
    }
}
