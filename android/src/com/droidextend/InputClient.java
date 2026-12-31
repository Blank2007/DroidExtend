package com.droidextend;

import android.util.Log;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;

/**
 * Sends touch events back to the PC over a second adb-reverse tunnel.
 *
 * The video comes host -> phone on 27183; this channel goes phone -> host on
 * 27184, so input never queues behind a keyframe. Each event is a fixed
 * 9-byte little-endian record:
 *
 *     action uint8   1 down | 2 move | 3 up | 4 scroll | 5 right click | 6 notice
 *     x      uint16  0..65535 across the picture being displayed
 *     y      uint16  0..65535
 *     z      uint32  scroll only: signed dx low half, signed dy high half
 *                    (notice: x carries the event code, see SCREEN_OFF below)
 *
 * Touch authentication (ADR-011): when a 64-hex secret is configured, each
 * new connection first waits up to 300 ms for a 9-byte challenge from the
 * host. If one arrives, the 4 response records are written straight to the
 * socket (never through the touch queue) before any ordinary record. A host
 * that sends nothing is an old host; the connection continues as a legacy
 * client, which is what a new phone paired with 2.4.9 needs. A host that
 * closes the connection instead (strict mode refusal, cooldown, or a wrong
 * key) is a rejection: we back off 1s, 2s, 4s, then 5s and never fall back to
 * unauthenticated records, because strict would reject those anyway and the
 * failure is exactly what the host's rate limit is counting.
 *
 * Everything here is best-effort: if the PC is not listening yet (or the app
 * started before 投屏 did) the sender just reconnects in the background and
 * touch silently does nothing until it lands. Input must never be able to
 * stall the video thread or the UI thread.
 */
public class InputClient {

    private static final String TAG = "DroidExtend";

    public static final int PORT = 27184;

    // The action codes and the queue itself live in InputQueue, which imports
    // nothing from Android so android/test/InputQueueTest.java can exercise the
    // overflow rules on a plain JVM. These aliases keep call sites unchanged.
    public static final int DOWN = InputQueue.DOWN;
    public static final int MOVE = InputQueue.MOVE;
    public static final int UP = InputQueue.UP;
    public static final int SCROLL = InputQueue.SCROLL;
    public static final int RCLICK = InputQueue.RCLICK;
    /** Not input at all: the phone telling the PC something happened to it. */
    public static final int NOTICE = InputQueue.NOTICE;

    public static final int SCREEN_OFF = 1;
    public static final int SCREEN_ON = 2;
    public static final int APP_GONE = 3;

    private static final int MAX_COORD = 65535;

    /**
     * How long a new connection waits for the host's auth challenge. The
     * stage 6 contract suggested ~300 ms, but on a real device behind
     * `adb reverse` the host-side accept can take about a second (measured
     * 1.06 s on the Xiaomi tablet): adbd completes the device-side TCP
     * handshake before it opens the host-side forward. A 300 ms timeout made
     * every keyed connection fall back to legacy handling. 2 s keeps the
     * handshake reliable; an old host only delays the first touch record.
     */
    private static final int AUTH_CHALLENGE_TIMEOUT_MS = 2000;
    /**
     * How long we listen after sending the response to notice the host closing
     * us. An accepted connection stays silent, so a read timeout means OK; EOF
     * or an I/O error means the proof was refused (or we are in auth cooldown).
     */
    private static final int AUTH_CONFIRM_TIMEOUT_MS = 250;
    private static final long BACKOFF_FIRST_MS = 1000;
    private static final long BACKOFF_MAX_MS = 5000;
    private static final long REFUSED_RETRY_MS = 700;

    /**
     * How often a position update may go out.
     *
     * Every write into the adb tunnel is a round of forwarding on the phone
     * side, and an unpaced finger produces one MOVE per touch sample -- a
     * 120 Hz panel while dragging emits those faster than the picture that
     * shows the result can be captured, encoded and sent back. A position
     * faster than the next frame is work the person holding the phone never
     * sees, and it is not free: the old build sent about 91 writes a second
     * where this one sends about 60.
     *
     * 16 ms is one frame at 60 fps, which is what the capture side runs at.
     * Positions are idempotent -- only the newest one matters -- so they are
     * paced and the intermediate ones are dropped; events (down, up, right
     * click, scroll) are not, so they go out at once.
     */
    private static final long MOVE_INTERVAL_MS = 16;

    private final String host;
    private final int port;
    private final Object lock = new Object();
    /** Everything waiting for the wire, overflow policy included. Guarded by {@link #lock}. */
    private final InputQueue queue = new InputQueue();

    private Socket socket;
    /** A socket still connecting/handshaking, so stop() can abort it. Guarded by lock. */
    private Socket connecting;
    private OutputStream out;
    /**
     * Touch v2 stream cipher (c2s) once the challenge/response handshake has
     * succeeded; null on a legacy connection with no challenge (plaintext).
     * Guarded by lock, installed together with out, and only applied by the
     * single worker thread.
     */
    private ChaCha20 cipher;
    private volatile boolean running;
    private Thread worker;

    /** Canonical 64-hex key, or null for the legacy (no AUTH) behaviour. */
    private volatile String secret;
    /** Reconnect pacing. Guarded by lock. */
    private long retryAt;
    private long backoffMs;

    public InputClient(String host, int port) {
        this.host = host;
        this.port = port;
    }

    /**
     * Stage 3 wireless: connect to a paired PC's LAN touch port and use the
     * per-pairing token as the touch-auth secret. The wire protocol is the
     * existing TouchAuth challenge/response handshake (see TouchAuth.java and
     * rust/dx-input/src/auth.rs); only the address and key differ from USB.
     */
    public InputClient(String host, int port, String secretHex) {
        this(host, port);
        setSecret(secretHex);
    }

    /**
     * Install or clear the touch-auth key. Accepts 64 hex characters
     * (upper/lower case, URL-style 00:01:.. separators allowed). Null or an
     * invalid value clears the key and restores the 2.4.9 legacy behaviour.
     * Changing the key drops the current connection so the next handshake uses
     * it; an unchanged key does not disturb a working connection.
     */
    public void setSecret(String text) {
        byte[] parsed = TouchAuth.parseSecret(text);
        String canonical = parsed == null ? null : TouchAuth.formatSecret(parsed);
        synchronized (lock) {
            String current = secret;
            if (canonical == null ? current == null : canonical.equals(current)) {
                return;
            }
            secret = canonical;
            backoffMs = 0;
            retryAt = 0;
            closeQuietly();
            lock.notifyAll();
        }
    }

    public void start() {
        if (running) {
            return;
        }
        running = true;
        worker = new Thread(new Runnable() {
            @Override public void run() {
                loop();
            }
        }, "droidextend-input");
        worker.setDaemon(true);
        worker.start();
    }

    public void stop() {
        running = false;
        synchronized (lock) {
            closeQuietly();
            lock.notifyAll();
        }
    }

    private void closeQuietly() {
        try {
            if (out != null) {
                out.close();
            }
        } catch (Throwable ignored) { }
        try {
            if (socket != null) {
                socket.close();
            }
        } catch (Throwable ignored) { }
        try {
            if (connecting != null) {
                connecting.close();
            }
        } catch (Throwable ignored) { }
        out = null;
        socket = null;
        connecting = null;
        cipher = null;
    }

    /** Result of one connect+handshake attempt. */
    private static final class Attempt {
        Socket socket;
        OutputStream out;
        ChaCha20 cipher;
        boolean rejected;
    }

    private void loop() {
        while (running) {
            Socket current;
            OutputStream sink;
            synchronized (lock) {
                current = socket;
                sink = out;
            }
            if (current == null) {
                long now = System.currentTimeMillis();
                long waitMs = 0;
                synchronized (lock) {
                    if (retryAt > now) {
                        waitMs = retryAt - now;
                    }
                }
                if (waitMs > 0) {
                    synchronized (lock) {
                        try {
                            lock.wait(waitMs);
                        } catch (InterruptedException e) {
                            return;
                        }
                    }
                    continue;
                }
                Attempt attempt = connect();
                synchronized (lock) {
                    if (!running) {
                        closeAttempt(attempt);
                        return;
                    }
                    if (attempt.socket != null) {
                        socket = attempt.socket;
                        out = attempt.out;
                        cipher = attempt.cipher;
                        backoffMs = 0;
                        retryAt = 0;
                        lock.notifyAll();
                    } else if (attempt.rejected) {
                        backoffMs = backoffMs == 0 ? BACKOFF_FIRST_MS
                                : Math.min(backoffMs * 2, BACKOFF_MAX_MS);
                        retryAt = System.currentTimeMillis() + backoffMs;
                        Log.w(TAG, "input auth rejected, retrying in " + backoffMs + " ms");
                    } else {
                        retryAt = System.currentTimeMillis() + REFUSED_RETRY_MS;
                    }
                    if (attempt.socket == null) {
                        // Nothing is listening (touch control off, or the
                        // tunnel is down). Taps recorded now would be replayed
                        // much later when the channel returns; drop them.
                        queue.clear();
                    }
                }
                continue;
            }
            byte[] batch = null;
            ChaCha20 batchCipher = null;
            int records = 0;
            synchronized (lock) {
                if (socket != current) {
                    continue;
                }
                long now = System.currentTimeMillis();
                int dropped = queue.takeDropped();
                if (dropped > 0) {
                    // The tunnel stayed unusable long enough for the whole
                    // backlog to go stale. Those events never reached the PC, so
                    // its idea of the gesture is half applied at best; the queue
                    // now owes it one release, which goes out with this batch.
                    Log.w(TAG, "input queue overflowed: " + dropped
                            + " stale event(s) dropped, releasing the held press");
                }
                batch = queue.drain(now, MOVE_INTERVAL_MS);
                if (batch == null) {
                    try {
                        lock.wait(queue.waitMs(now, MOVE_INTERVAL_MS));
                    } catch (InterruptedException e) {
                        return;
                    }
                    continue;
                }
                records = batch.length / InputQueue.SIZE;
                sink = out;
                batchCipher = cipher;
            }
            // write outside the lock: the UI thread must never wait on the wire
            long t0 = System.nanoTime();
            try {
                // v2: every 9-byte record from here on is c2s ciphertext; the
                // cipher is continuous across batches. Legacy (null) stays plain.
                if (batchCipher != null) {
                    batchCipher.apply(batch, 0, batch.length);
                }
                sink.write(batch);
                sink.flush();
            } catch (IOException e) {
                Log.w(TAG, "input write failed: " + e);
                synchronized (lock) {
                    if (socket == current) {
                        closeQuietly();
                        // The batch never landed; anything queued while the
                        // write was in flight is stale too, so do not replay it
                        // after reconnecting.
                        queue.clear();
                    }
                }
                continue;
            }
            long ms = (System.nanoTime() - t0) / 1000000L;
            if (ms >= 15) {
                // A slow write is the whole reason this class batches: it means
                // the tunnel is the bottleneck, not us, and the batch size is
                // what keeps the cursor from drifting behind the finger.
                Log.w(TAG, "input write slow: " + ms + " ms for " + records
                        + " record(s)");
            }
        }
    }

    /**
     * Connect and, when a secret is configured, run the challenge/response
     * handshake before returning. Runs outside {@link #lock} so UI touch
     * enqueueing is never blocked by the network.
     */
    private Attempt connect() {
        Attempt attempt = new Attempt();
        Socket s = null;
        boolean tcpConnected = false;
        String key = secret;
        try {
            s = new Socket();
            s.setTcpNoDelay(true);
            synchronized (lock) {
                if (!running) {
                    return attempt;
                }
                connecting = s;
            }
            s.connect(new InetSocketAddress(host, port), 1200);
            tcpConnected = true;
            OutputStream os = s.getOutputStream();
            if (key != null) {
                byte[] secretBytes = TouchAuth.parseSecret(key);
                if (secretBytes != null) {
                    if (!handshake(s, os, secretBytes, attempt)) {
                        attempt.rejected = true;
                        closeSocketQuietly(s);
                        return attempt;
                    }
                }
            }
            synchronized (lock) {
                connecting = null;
                if (!running) {
                    closeSocketQuietly(s);
                    return attempt;
                }
            }
            attempt.socket = s;
            attempt.out = os;
            Log.i(TAG, "input channel connected to " + host + ":" + port);
            return attempt;
        } catch (IOException e) {
            closeSocketQuietly(s);
            synchronized (lock) {
                connecting = null;
            }
            if (tcpConnected && key != null) {
                // Connected, then broke during the auth exchange: the host is
                // refusing us (bad key or rate-limit cooldown). Never downgrade.
                attempt.rejected = true;
                Log.w(TAG, "input auth exchange failed: " + e);
            }
            return attempt;
        }
    }

    /**
     * Returns true when the connection may proceed (authenticated, or legacy
     * host that sent no challenge). Returns false when the host closed the
     * connection or sent something that is not a challenge.
     */
    private boolean handshake(Socket s, OutputStream os, byte[] secretBytes, Attempt attempt)
            throws IOException {
        InputStream in = s.getInputStream();
        byte[] challenge = new byte[TouchAuth.RECORD_SIZE];
        int got = 0;
        boolean eof = false;
        long deadline = System.nanoTime() + AUTH_CHALLENGE_TIMEOUT_MS * 1000000L;
        s.setSoTimeout(AUTH_CHALLENGE_TIMEOUT_MS);
        while (got < challenge.length) {
            long remainMs = (deadline - System.nanoTime()) / 1000000L;
            if (remainMs <= 0) {
                break;
            }
            s.setSoTimeout((int) Math.max(1, remainMs));
            int n;
            try {
                n = in.read(challenge, got, challenge.length - got);
            } catch (SocketTimeoutException timeout) {
                break;
            }
            if (n < 0) {
                eof = true;
                break;
            }
            got += n;
        }
        if (got == 0) {
            if (eof) {
                // Host closed without a challenge: strict refusal or cooldown.
                return false;
            }
            // Silence for the full challenge window: an old host (Python 2.4.9)
            // never writes here. adb reverse can add ~1 s before accept.
            Log.i(TAG, "input host sent no challenge, continuing as legacy client");
            return true;
        }
        if (got < challenge.length || eof || !TouchAuth.isChallenge(challenge, 0)) {
            Log.w(TAG, "input host sent an unexpected handshake");
            return false;
        }
        byte[] nonce = TouchAuth.nonceFromChallenge(challenge, 0);
        byte[] response = TouchAuth.responseRecords(secretBytes, nonce);
        os.write(response);
        os.flush();
        // The host never writes after the challenge. Wait briefly to catch an
        // immediate close (failed proof); a read timeout means it kept us.
        s.setSoTimeout(AUTH_CONFIRM_TIMEOUT_MS);
        try {
            int b = in.read();
            if (b < 0) {
                Log.w(TAG, "input auth rejected by host");
                return false;
            }
            // No other server-to-client message exists on this channel.
            Log.w(TAG, "input unexpected post-auth byte from host");
            return false;
        } catch (SocketTimeoutException stillOpen) {
            // Expected on success.
        } catch (IOException e) {
            Log.w(TAG, "input auth rejected by host: " + e);
            return false;
        } finally {
            try {
                s.setSoTimeout(0);
            } catch (IOException ignored) { }
        }
        // Derive the touch stream cipher from the same 4 challenge bytes
        // (already little-endian, matching Rust's nonce.to_le_bytes()). The
        // 36 response bytes above stay plaintext; every touch record from here
        // on is encrypted with this continuous c2s stream.
        attempt.cipher = SecureStream.touchCipher(secretBytes, nonce);
        Log.i(TAG, "input auth accepted");
        return true;
    }

    private void closeAttempt(Attempt attempt) {
        try {
            if (attempt.out != null) {
                attempt.out.close();
            }
        } catch (Throwable ignored) { }
        closeSocketQuietly(attempt.socket);
    }

    private static void closeSocketQuietly(Socket s) {
        try {
            if (s != null) {
                s.close();
            }
        } catch (Throwable ignored) { }
    }

    /** Called from the UI thread: enqueue only, never touch the socket here. */
    private void send(int action, int x, int y, int z) {
        synchronized (lock) {
            queue.add(action, x, y, z);
            lock.notifyAll();
        }
    }

    /** nx, ny are 0..1 inside the video rectangle the phone is showing. */
    public void touch(int action, float nx, float ny) {
        send(action, clamp(nx), clamp(ny), 0);
    }

    public void scroll(float dx, float dy) {
        int ix = (int) Math.max(-32768, Math.min(32767, dx)) & 0xFFFF;
        int iy = (int) Math.max(-32768, Math.min(32767, dy)) & 0xFFFF;
        send(SCROLL, 0, 0, ix | (iy << 16));
    }

    /**
     * Tell the PC something happened to us.
     *
     * Best-effort like everything else here: if the screen is going off the
     * write may not make it out, which is exactly why the PC also has a
     * watchdog rather than trusting this to always arrive.
     */
    public void notice(int code) {
        send(NOTICE, code, 0, 0);
    }

    /**
     * Wait for the queue to drain, so a notice queued just before shutdown has a
     * chance to reach the wire. stop() closes the socket outright, which would
     * otherwise throw the last record away -- and the last record is the one
     * saying we are going away.
     */
    public void flush(long timeoutMs) {
        long deadline = System.currentTimeMillis() + timeoutMs;
        synchronized (lock) {
            while (!queue.isEmpty() && System.currentTimeMillis() < deadline) {
                try {
                    lock.wait(30);
                } catch (InterruptedException e) {
                    return;
                }
            }
        }
    }

    private static int clamp(float v) {
        int i = Math.round(v * MAX_COORD);
        if (i < 0) {
            return 0;
        }
        return Math.min(i, MAX_COORD);
    }
}
