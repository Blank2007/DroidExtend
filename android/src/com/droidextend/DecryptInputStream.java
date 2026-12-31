package com.droidextend;

import java.io.IOException;
import java.io.InputStream;

/**
 * Decrypting {@link InputStream} for the protocol v2 downlink.
 *
 * <p>Reads ciphertext from the wrapped stream into an 8 KB buffer, decrypts
 * whole chunks in place with the continuous ChaCha20 keystream and hands out
 * plaintext. {@link #read()} works byte by byte (DataInputStream.readInt()
 * calls it), and read(byte[], off, len) returns whatever is buffered without
 * touching the wire when possible, so the framing code stays unchanged.
 */
public final class DecryptInputStream extends InputStream {

    private static final int BUFFER_SIZE = 8192;

    private final InputStream in;
    private final ChaCha20 cipher;
    private final byte[] buffer = new byte[BUFFER_SIZE];
    private int pos;
    private int limit;
    private boolean eof;
    private boolean closed;

    /**
     * @param in     raw socket input (ciphertext)
     * @param cipher the s2c ChaCha20 direction of {@link SecureStream.Session#incoming}
     */
    public DecryptInputStream(InputStream in, ChaCha20 cipher) {
        if (in == null) {
            throw new NullPointerException("in");
        }
        if (cipher == null) {
            throw new NullPointerException("cipher");
        }
        this.in = in;
        this.cipher = cipher;
    }

    @Override
    public int read() throws IOException {
        if (pos >= limit && !fill()) {
            return -1;
        }
        return buffer[pos++] & 0xFF;
    }

    @Override
    public int read(byte[] b, int off, int len) throws IOException {
        if (b == null) {
            throw new NullPointerException("b");
        }
        if (off < 0 || len < 0 || off > b.length - len) {
            throw new IndexOutOfBoundsException(
                    "off=" + off + " len=" + len + " b.length=" + b.length);
        }
        if (len == 0) {
            return 0;
        }
        if (pos >= limit && !fill()) {
            return -1;
        }
        int n = Math.min(len, limit - pos);
        System.arraycopy(buffer, pos, b, off, n);
        pos += n;
        return n;
    }

    @Override
    public int available() throws IOException {
        // Only plaintext already decrypted; never expose ciphertext byte counts.
        int plain = limit - pos;
        return plain > 0 ? plain : 0;
    }

    private boolean fill() throws IOException {
        if (eof) {
            return false;
        }
        int n;
        do {
            n = in.read(buffer, 0, buffer.length);
        } while (n == 0);
        if (n < 0) {
            eof = true;
            pos = 0;
            limit = 0;
            return false;
        }
        cipher.apply(buffer, 0, n);
        pos = 0;
        limit = n;
        return true;
    }

    @Override
    public void close() throws IOException {
        if (closed) {
            return;
        }
        closed = true;
        in.close();
    }
}
