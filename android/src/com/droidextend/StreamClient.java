package com.droidextend;

import android.os.SystemClock;
import android.util.Log;

import java.io.DataInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;

/** Connects to the host through `adb reverse`, reads the handshake, pumps access units. */
public class StreamClient extends Thread {

    private static final String TAG = "DroidExtend";
    private static final int MAX_UNIT = 8 * 1024 * 1024;
    // How long to wait for the host's DXC2 nonce line during the wireless v2
    // handshake before giving up and letting the retry loop dial again.
    private static final int SECURE_HANDSHAKE_TIMEOUT_MS = 5000;
    // If more than this is sitting in the socket we are behind, and every byte
    // in there is added latency.  768 KB was ~2 s of delay at 3 Mbps; 384 KB
    // is still generous for a momentary burst but caps the wait at a level
    // where jumping to the next keyframe is better than catching up.
    // The two devices' monotonic clocks run at slightly different rates -- a
    // consumer crystal is good to roughly 50 ppm -- so the offset measured once
    // at the handshake slowly stops being true.  Left alone, that drift is added
    // to every sample and the overlay reports it as latency that keeps growing
    // (3 ms becoming 60 ms over half an hour) while the picture feels identical.
    //
    // The fastest frame in a report window is the best estimate of "the pipeline
    // is empty right now".  If that minimum moves away from the reference by a
    // little, it is drift and the offset takes it out -- in either direction; a
    // slower crystal makes the reported number shrink until it goes negative.  A
    // move larger than any crystal could manage in one window is a real change in
    // latency, and then the new level becomes the reference instead.
    private static final long DRIFT_MIN_US = 50;     // below this it is just jitter
    private static final long DRIFT_CAP_US = 1500;   // above this it cannot be drift
    // A frame that left the host longer ago than this is stale, and so is every
    // frame behind it in the socket; see VideoDecoder.skipToNextKey.  120 ms is
    // far above the normal 0-2 ms and low enough that a backlog gets caught
    // while it is still one frame deep instead of two seconds deep; firing this
    // late used to cost a visible stutter and left the delay permanently higher.
    // 2026-12-28: raised from 120 ms to 400 ms.  On MIUI (HyperOS) every flush
    // makes the system's video-fps watcher report 0 fps, which toggles the display
    // refresh mode (setFrameRateVideoToDisplay state 0/1); that toggle itself
    // stalls the pipeline by 150-250 ms, which tripped the old threshold again --
    // a flush -> mode toggle -> stall -> flush loop with hundreds of keyframe
    // requests a minute.  A single hiccup shorter than 400 ms is now ridden out.
    private static final long STALE_SKIP_US = 400000;
    // How long to sit on one access unit while the decoder says "no room yet".
    // Waiting here is not the same as sleeping: while this thread is not reading
    // the socket, the host's write blocks and its encoder drops the frame
    // *before* encoding it, which is the only place a frame can go missing
    // without corrupting the P frames that follow.  See VideoDecoder.queue().
    private static final long FEED_RETRY_MS = 100;

    public interface Listener {
        void onStatus(String text, boolean streaming);

        /** Fired once per connection with the geometry from the host handshake. */
        void onVideoSize(int width, int height, int fps);

        /** Fired roughly twice a second while video is flowing. */
        void onStats(Stats stats);

        /** Fired once per connection with the host's description of the picture. */
        void onNote(String note);

        /**
         * Fired once, a minute after a link that had been up went away.
         *
         * The reader retries for ever and the app stays put: a cable that
         * comes back is a picture that comes back, without anybody pressing
         * 开始投屏.  This is only the hint that says "let the tablet dim" --
         * see IDLE_RELEASE_MS.
         */
        void onDisconnected();

        /**
         * Fired once when a link that had been up goes away (stopped stream,
         * unplugged cable, PC gone), and again only after a later reconnect
         * has also been lost.  The retry loop keeps running; this is the hint
         * the Activity uses to schedule its short auto-exit grace period.
         */
        void onLinkLost();
    }

    private final String host;
    private final int port;
    // Stage 3 wireless only: per-pairing 32-byte token as 64 lowercase hex, sent
    // as "DXA1 <hex>\n" right after the DXH1 hello. Null for every USB session.
    private volatile String authTokenHex;
    // True for a Wi-Fi session.  Only changes what a lost link says: there is
    // no cable to plug back in, so the USB recovery hint would be wrong.
    private volatile boolean wireless;
    // The fastest rate this panel can display, 0 when unknown.  Announced to
    // the host before the handshake, so it can choose the capture rate.
    private final int panelMaxHz;
    // True while the tablet is standing up.  The host uses it to decide which
    // way round the virtual screen should be, so a tablet held upright gets a
    // tall desktop instead of a wide one with bars above and below.
    private volatile boolean portrait;
    private final VideoDecoder decoder;
    private final Listener listener;
    private volatile boolean running = true;
    private Socket socket;
    private OutputStream control;
    // Protocol v2 (wireless with token): uplink bytes are encrypted with the
    // c2s ChaCha20 stream before they reach the socket. Guarded by upLock
    // together with control so the handshake's facing line and later up()
    // lines share one keystream in exact wire order. While uplinkEncrypted is
    // false the legacy plaintext path is used (USB, no token).
    private boolean uplinkEncrypted;
    private ChaCha20 outgoingCipher;
    // The decoder reports from its own thread while the pump thread sends its
    // statistics; both write the same OutputStream, so they take turns.
    private final Object upLock = new Object();
    private long clockSkewUs;
    // True once a handshake has come through.  Only a link that was up can be
    // "lost": at start-up the PC is often not listening yet, and that must not
    // close the app.
    private volatile boolean everConnected;
    // Set once onLinkLost() has been reported for the current outage; cleared
    // by the next successful handshake so a later outage reports again.
    private volatile boolean linkLostNotified;
    // How long a lost link waits before the phone is allowed to dim.
    //
    // 2.4.9: this used to be 10 s and the app *quit*.  Unplugging the
    // cable for longer than that -- which is what people do -- then meant
    // picking the tablet up and pressing 开始投屏 again, and that is the
    // report this version answers.  Nothing on this side has to give up:
    // the reader keeps retrying (it always did; that is what makes
    // "start the phone first" work), the PC keeps its listener open, and
    // only the adb tunnel dies with the cable.  So the link is waited on
    // for as long as it takes, and after a minute the wake lock is
    // released so the tablet can go dark instead of holding a lit black
    // screen.
    private static final long IDLE_RELEASE_MS = 60000;

    public StreamClient(String host, int port, VideoDecoder decoder, Listener listener,
                        int panelMaxHz) {
        this.host = host;
        this.port = port;
        this.decoder = decoder;
        this.listener = listener;
        this.panelMaxHz = panelMaxHz;
        setName("droid-extend-stream");
    }

    /**
     * Wireless LAN session (stage 3): stream from a paired PC's LAN address
     * with the per-pairing token. The token is written once per connection as
     * "DXA1 <64 lowercase hex>\n" directly after the DXH1 hello line, which is
     * what the host's wireless StreamServer expects. A null/blank token keeps
     * the legacy behaviour exactly as the five-argument constructor.
     */
    public StreamClient(String host, int port, VideoDecoder decoder, Listener listener,
                        int panelMaxHz, String tokenHex) {
        this(host, port, decoder, listener, panelMaxHz);
        setAuthToken(tokenHex);
    }

    /** Install or clear the wireless token; anything but 64 hex digits clears it. */
    public void setAuthToken(String tokenHex) {
        this.authTokenHex = canonicalAuthToken(tokenHex);
    }

    /** Mark this client as a Wi-Fi session (affects the link-lost status text). */
    public void setWireless(boolean on) {
        wireless = on;
    }

    private static String canonicalAuthToken(String text) {
        if (text == null) {
            return null;
        }
        String s = text.trim();
        if (s.length() != 64) {
            return null;
        }
        for (int i = 0; i < 64; i++) {
            char c = s.charAt(i);
            boolean hex = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
            if (!hex) {
                return null;
            }
        }
        return s.toLowerCase(java.util.Locale.ROOT);
    }

    /** Say which way the tablet is being held; read by the next hello. */
    public void setPortrait(boolean upright) {
        portrait = upright;
    }

    public void shutdown() {
        running = false;
        try { if (socket != null) socket.close(); } catch (IOException ignored) { }
        interrupt();
    }

    /**
     * The user tapped 「重新连接」: drop whatever attempt is in flight and let
     * the loop dial again right away instead of waiting out the retry delay.
     */
    public void reconnectNow() {
        try { if (socket != null) socket.close(); } catch (IOException ignored) { }
        interrupt();
    }

    private void status(String s, boolean streaming) {
        if (listener != null) listener.onStatus(s, streaming);
    }

    private void videoSize(int w, int h, int fps) {
        if (listener != null) listener.onVideoSize(w, h, fps);
    }

    private void stats(Stats s) {
        if (listener != null) listener.onStats(s);
    }

    @Override
    public void run() {
        // Reading the socket is on the critical path: a late wake-up here is a
        // late frame on the tablet.
        try {
            android.os.Process.setThreadPriority(
                    android.os.Process.THREAD_PRIORITY_URGENT_DISPLAY);
        } catch (Throwable ignored) { }
        byte[] unit = new byte[512 * 1024];
        long deadSince = 0;
        boolean toldIdle = false;
        int fails = 0;
        while (running) {
            try {
                connectAndStream(unit);
                deadSince = 0;
                toldIdle = false;
                fails = 0;
            } catch (Throwable t) {
                if (running) {
                    if (everConnected) {
                        // 2.4.9: say what actually happened.  "Waiting for the
                        // PC..." is also the line shown before the first
                        // connection ever, so an unplugged cable looked exactly
                        // like a PC that had never been started.
                        if (wireless) {
                            status(Lang.t("已断开连接", "Disconnected"), false);
                        } else {
                            status(Lang.t("和电脑端的连接断了，插回数据线会自动恢复",
                                          "Link to the PC is down -- replug the cable "
                                          + "and it comes back"), false);
                        }
                        if (!linkLostNotified) {
                            linkLostNotified = true;
                            if (listener != null) {
                                listener.onLinkLost();
                            }
                        }
                        long now = SystemClock.elapsedRealtime();
                        if (deadSince == 0) {
                            deadSince = now;
                        } else if (!toldIdle && now - deadSince >= IDLE_RELEASE_MS) {
                            // Once, after a minute: the Activity lets the
                            // tablet dim.  Nothing quits -- see IDLE_RELEASE_MS.
                            toldIdle = true;
                            if (listener != null) {
                                listener.onDisconnected();
                            }
                        }
                    } else {
                        status(Lang.t("等待电脑端…", "Waiting for the PC…"), false);
                    }
                    // A cable that stays out would otherwise print this
                    // line forty times a minute for as long as it is out.
                    if (fails == 0 || fails % 30 == 0) {
                        Log.w(TAG, "stream ended: " + t + (fails > 0 ? " (retry " + fails + ")" : ""));
                    }
                    fails++;
                }
            } finally {
                decoder.reset();
                closeQuietly();
            }
            if (!running) {
                break;
            }
            try { Thread.sleep(700); } catch (InterruptedException ignored) { }
        }
        status(Lang.t("已停止", "Stopped"), false);
    }

    private void closeQuietly() {
        // Close the socket first: that unblocks any up() writer holding
        // upLock on a dead peer, so taking upLock below cannot deadlock.
        try { if (socket != null) socket.close(); } catch (IOException ignored) { }
        socket = null;
        synchronized (upLock) {
            control = null;
            uplinkEncrypted = false;
            outgoingCipher = null;
        }
    }

    /**
     * Send one log line back to the host.
     *
     * Video only ever travels PC->phone, so a black picture on the phone used
     * to be invisible in the PC's log: "the frames never arrived" and "the
     * decoder was handed frames it never put on screen" looked exactly the
     * same from there.  Every interesting thing the decoder does travels up
     * this channel as "DXL1 <text>", and the host writes it into its log with
     * a 手机: (phone) prefix.
     */
    public void note(String text) {
        up("DXL1 " + text);
    }

    /** Last time a keyframe was asked for, to keep the uplink quiet. */
    private long lastKeyAskMs;

    /**
     * Ask the host to encode the next picture as an IDR.
     *
     * The host runs an infinite GOP since 2.1.2: keyframes cost several frames'
     * worth of bits and were the only thing making the wire burst, so it no
     * longer sends one every second.  The price is that a decoder which arrived
     * late, lost its SPS/PPS, or had to skip a backlog would wait for ever, so
     * it asks here and the host forces an IDR on the next picture.
     *
     * Rate-limited to four a second: a starving decoder calls this on every
     * frame it cannot use.
     */
    public void requestKeyframe() {
        long now = SystemClock.elapsedRealtime();
        synchronized (upLock) {
            if (now - lastKeyAskMs < 250) {
                return;
            }
            lastKeyAskMs = now;
        }
        up("DXK1");
    }

    private void up(String line) {
        synchronized (upLock) {
            OutputStream os = control;
            if (os == null) {
                return;
            }
            if (uplinkEncrypted) {
                ChaCha20 cipher = outgoingCipher;
                if (cipher == null) {
                    return;
                }
                try {
                    os.write(SecureStream.encryptLine(cipher, line));
                    os.flush();
                } catch (Throwable ignored) {
                    // The socket may be gone; the stream itself will notice.
                }
                return;
            }
            try {
                os.write((line + "\n").getBytes("UTF-8"));
                os.flush();
            } catch (Throwable ignored) {
                // The socket may be gone; the stream itself will notice.
            }
        }
    }

    private void connectAndStream(byte[] unit) throws IOException {
        // A Wi-Fi link that was up keeps saying "已断开连接" while it retries:
        // during the Activity's auto-exit grace period that is the only text on
        // screen, and alternating it with "Connecting to ..." every 700 ms made
        // it flash.  The first-ever connection still announces the attempt,
        // exactly like the USB path always has.
        if (!(wireless && everConnected)) {
            status(Lang.t("连接 ", "Connecting to ") + host + ":" + port + " …", false);
        }
        Socket s = new Socket();
        s.setTcpNoDelay(true);
        s.setReceiveBufferSize(1024 * 1024);
        s.connect(new InetSocketAddress(host, port), 3000);
        socket = s;
        OutputStream os = s.getOutputStream();
        InputStream raw = s.getInputStream();
        // Tell the host what this panel can actually show, *before* it starts
        // encoding.  It used to encode at whatever fps the user picked -- 144
        // into this 120 Hz panel -- and nothing upstream knew the difference:
        // the extra frames were decoded and dropped, the socket backlog grew,
        // the guard below jumped to the next keyframe, and the picture froze
        // for up to a GOP every few seconds.  Measured: 144 fps froze every
        // ~4 s, 120 fps never did.
        //
        // The line travels in the direction no 1.6.x host ever read, so an old
        // PC just ignores it; a host that does read it picks the rate before
        // ffmpeg starts.  Nothing is sent when the rate is unknown.
        // Wireless v2: DXH2 carries the rate and DXA2 a client nonce, then the
        // host answers with DXC2 and everything after the proof is encrypted
        // (see SecureStream / rust/dx-protocol/src/secure.rs). No token
        // configured (USB) keeps the legacy DXH1 + DXA1 + plaintext path
        // byte-for-byte as it was before.
        String token = authTokenHex;
        int hz = panelMaxHz > 0 ? panelMaxHz : 0;
        // A separate line, not another word on the hello: a 1.8.5 host parses
        // the hello with a plain float() and would drop the whole line -- and
        // the refresh rate with it -- if a second number appeared after it.
        // Unknown lines are ignored by every version.
        String facingLine = "DXP1 " + (portrait ? 1 : 0);
        byte[] facing = (facingLine + "\n").getBytes("UTF-8");
        byte[] helloV1 = null;
        DataInputStream in;
        SecureStream.Session secure = null;
        if (token == null) {
            // Legacy v1 (USB): unchanged behaviour. Publish the stream before
            // the first hello so up() can write plaintext lines as before.
            synchronized (upLock) {
                control = os;
                uplinkEncrypted = false;
                outgoingCipher = null;
            }
            if (panelMaxHz > 0) {
                helloV1 = ("DXH1 " + hz + "\n").getBytes("UTF-8");
                os.write(helloV1);
                os.flush();
            }
            os.write(facing);
            os.flush();
            in = new DataInputStream(raw);
        } else {
            // Protocol v2. Do not publish control until the session keys are
            // derived: any up() call made while the handshake is in flight is
            // dropped, never written as plaintext onto the encrypted channel.
            synchronized (upLock) {
                control = null;
                uplinkEncrypted = false;
                outgoingCipher = null;
            }
            byte[] tokenBytes = TouchAuth.parseSecret(token);
            if (tokenBytes == null || tokenBytes.length != SecureStream.TOKEN_LEN) {
                throw new IOException("v2 handshake: configured auth token is not 64 hex digits");
            }
            byte[] cn = SecureStream.randomNonce();
            os.write(SecureStream.clientHelloLine(hz).getBytes("UTF-8"));
            os.write(SecureStream.clientNonceLine(cn).getBytes("UTF-8"));
            os.flush();
            String serverLine;
            s.setSoTimeout(SECURE_HANDSHAKE_TIMEOUT_MS);
            try {
                serverLine = SecureStream.readLine(raw, SecureStream.MAX_LINE_BYTES);
            } catch (java.net.SocketTimeoutException timeout) {
                throw new IOException("v2 handshake: timed out waiting for DXC2 server nonce", timeout);
            } catch (IOException e) {
                throw new IOException("v2 handshake: failed to read DXC2 server nonce: "
                        + e.getMessage(), e);
            } finally {
                s.setSoTimeout(0);
            }
            byte[] sn;
            try {
                sn = SecureStream.parseServerNonceLine(serverLine);
            } catch (IllegalArgumentException e) {
                throw new IOException("v2 handshake: " + e.getMessage());
            }
            os.write(SecureStream.clientProofLine(tokenBytes, cn, sn).getBytes("UTF-8"));
            os.flush();
            secure = SecureStream.session(tokenBytes, cn, sn);
            // From here on every byte from the host is s2c ciphertext: the
            // DXS3 header, the note, and each frame's len/stamp/payload.
            in = new DataInputStream(new DecryptInputStream(raw, secure.incoming));
            Log.i(TAG, "v2 handshake sent; channel encrypted");
        }

        byte[] magic = new byte[4];
        in.readFully(magic);
        if (magic[0] != 'D' || magic[1] != 'X' || magic[2] != 'S'
                || (magic[3] != '2' && magic[3] != '3')) {
            throw new IOException("bad handshake " + new String(magic));
        }
        int w = readIntLE(in);
        int h = readIntLE(in);
        int fps = readIntLE(in);
        long hostNowUs = readLongLE(in);
        String note = "";
        if (magic[3] == '3') {
            int n = in.read();
            if (n > 0) {
                byte[] nb = new byte[n];
                in.readFully(nb);
                note = new String(nb, "UTF-8");
            }
        }
        // The two clocks have a fixed, unknown offset; assume the handshake
        // crossed the cable instantly (<1 ms over adb reverse) and use it to
        // line them up.  Everything after this measures capture -> display.
        clockSkewUs = SystemClock.elapsedRealtimeNanos() / 1000 - hostNowUs;
        if (secure == null) {
            // Send the panel rate a second time, now that the handshake is through.
            // The first copy can arrive late -- measured: the first connect after
            // adb reverse was set up took ~1 s to show up, long after the PC's 0.8 s
            // read window -- and a host that missed it keeps a background listener
            // waiting for exactly this line (server.StreamServer._hello_watch), so
            // the second copy lets it restart the encoder at the right rate instead
            // of running at the wrong one for the whole session.
            if (helloV1 != null) {
                os.write(helloV1);
                os.flush();
            }
            os.write(facing);
            os.flush();
        } else {
            // v2: the host already has hz from DXH2 and the session is bound to
            // this handshake, so never resend hello. Only facing goes out,
            // encrypted with c2s, under upLock so it stays in wire order with
            // any up() line that follows.
            synchronized (upLock) {
                control = os;
                outgoingCipher = secure.outgoing;
                uplinkEncrypted = true;
                os.write(SecureStream.encryptLine(secure.outgoing, facingLine));
                os.flush();
            }
        }
        decoder.setClockSkew(clockSkewUs);
        // The note names the encoder ("NVENC HEVC", "x265", "AMF HEVC", ...), so
        // it is also how the phone learns which MIME type to decode.  H.264 is
        // the default and the only thing older hosts send.
        decoder.setCodec(note.contains("HEVC") || note.contains("x265"));
        decoder.setFormat(w, h, fps);
        videoSize(w, h, fps);
        if (listener != null) {
            listener.onNote(note);
        }
        everConnected = true;
        linkLostNotified = false;
        status(w + "x" + h + " @" + fps + "fps  " + Lang.t("已连接", "connected"), true);
        Log.i(TAG, "handshake " + w + "x" + h + "@" + fps + " skew=" + clockSkewUs
                + "us note=" + note);

        // Frames dropped after decoding (several ready for one vsync).
        long dropPrev = decoder.droppedOutputFrames();
        long frames = 0;
        long shownPrev = decoder.renderedFrames();
        long bytes = 0;
        long lastReport = System.currentTimeMillis();
        // The stats are refreshed every 2 s (the overlay and the host both read
        // them), but the log line is written every fifth refresh, and straight
        // away when the stream starts dropping frames: one line every ten
        // seconds is a record, one every two seconds is noise.
        int reportCount = 0;
        long latSum = 0;
        int latCount = 0;
        long latMin = Long.MAX_VALUE;
        // The handshake timestamp is taken on the host before the header is
        // written, so anything the host did between the two lands in the clock
        // offset.  Measured: it is usually under a millisecond, but it once came
        // out 10 ms the wrong way and every latency sample was then negative --
        // the overlay showed 0 ms and not a single sample was counted.  So the
        // absolute minimum is watched as well: latMin above only follows
        // positive samples (the drift correction needs that), while latMinAll
        // below includes negative ones and is used to catch a handshake that
        // landed on the wrong side of zero.
        long latMinAll = Long.MAX_VALUE;
        // Once the offset has been corrected there is nothing left to correct:
        // a handshake lands on the wrong side of zero at most once per session.
        // Until then the early check runs every ten frames, because the stall
        // that spoils the handshake does not always happen in the first tenth
        // of a second (measured: one run wasted the whole first window at
        // fps=41 with a p90 of 82 ms because the stall came 300 ms in).
        boolean clockFixed = false;
        // The reference the drift is measured against: the window minimum of a
        // window that looked trustworthy.  It is only moved when the level
        // genuinely changes, never to "keep up" with the drift.
        long latFloorUs = Long.MIN_VALUE;
        while (running) {
            int len = readIntLE(in);
            if (len <= 0 || len > MAX_UNIT) {
                throw new IOException("bad frame length " + len);
            }
            long stampUs = readLongLE(in);
            if (len > unit.length) {
                unit = new byte[len];
            }
            in.readFully(unit, 0, len);
            bytes += len + 12;      // + the length and timestamp prefixes

            // Nothing is skipped here any more.  The host now writes straight
            // to the socket, so a phone that falls behind simply stops reading
            // and the encoder upstream drops frames *before* encoding them --
            // the only place a frame can go missing without corrupting the P
            // frames that reference it.
            long recvUs = SystemClock.elapsedRealtimeNanos() / 1000 - clockSkewUs;
            long latUs = recvUs - stampUs;
            // Falling behind shows up here first: this frame left the host far
            // too long ago to be worth decoding, and everything behind it in the
            // socket is just as old.  Left alone, the delay stays at whatever the
            // stall was for as long as the stream runs.
            if (latUs > STALE_SKIP_US) {
                decoder.skipToNextKey("behind by " + (latUs / 1000) + " ms");
            }
            // feed() answers false when the decoder has no free input buffer at
            // this instant.  The comment inside VideoDecoder says the caller
            // waits and retries, and this is that caller: throwing the unit away
            // instead puts a hole in the P-frame chain *and* leaves the socket
            // backlog growing at full speed, which is exactly how the delay used
            // to climb from 15 ms to 40 ms over a few minutes and never come
            // back down.  Stopping the reads for a moment pushes the pressure
            // back up to the host, where dropping is free.
            long retryUntil = SystemClock.elapsedRealtime() + FEED_RETRY_MS;
            while (running && !decoder.feed(unit, 0, len, stampUs, recvUs)) {
                if (SystemClock.elapsedRealtime() >= retryUntil) {
                    // The decoder cannot keep up at all, not even a burst:
                    // resynchronise on the next IDR rather than smearing.
                    decoder.skipToNextKey("decoder busy");
                    break;
                }
                SystemClock.sleep(1);
            }
            frames++;
            // A slightly negative latUs is not a frame that went back in time,
            // it is the two clocks disagreeing; the correction below pulls that
            // towards zero.  Dropping those samples used to make the whole
            // statistic vanish whenever the handshake landed the other way.
            if (latUs > -1000000L && latUs < 5000000L) {
                latSum += latUs > 0 ? latUs : 0;
                latCount++;
                // latMin keeps its old meaning on purpose: the smallest
                // *positive* transfer time seen.  The drift correction below
                // compares it with the floor of the first window, so feeding it
                // small negative samples would make that correction chase
                // noise and pull the clock offset back and forth.
                if (latUs > 0 && latUs < latMin) {
                    latMin = latUs;
                }
                if (latUs < latMinAll) {
                    latMinAll = latUs;
                }
            }

            // The handshake puts the two clocks together exactly once, from a
            // timestamp the host reads just before it writes the header.  When
            // the host happens to stall right there (starting the encoder, a
            // busy disk) the offset lands hundreds of milliseconds the wrong
            // side and every frame looks like it arrived before it was sent.
            // Waiting for the two-second report would leave the overlay
            // reading 0 ms for the first two seconds, so look every ten frames
            // (a twelfth of a second) until it has been corrected once.
            if (!clockFixed && frames % 10 == 0 && frames <= 120
                    && latMinAll != Long.MAX_VALUE && latMinAll < -3000L) {
                long fix = Math.max(latMinAll, -2000000L);
                clockSkewUs += fix;
                decoder.setClockSkew(clockSkewUs);
                decoder.clearLatency();
                Log.i(TAG, "clock fix (early): frames arrived " + (fix / 1000.0)
                        + " ms before they were sent, offset corrected");
                clockFixed = true;
                latMinAll = Long.MAX_VALUE;
                latFloorUs = Long.MIN_VALUE;
                latMin = Long.MAX_VALUE;
                // The samples taken before the fix were all negative and got
                // counted as zero, so this first two-second window used to
                // report p50 0 ms and a p90 of -1 -- "not measured yet"
                // dressed up as a latency figure.  Start the window over --
                // including the frame and byte counters, or the first report
                // counts frames from before the correction against a window
                // that only starts now (it read 164 fps for a 120 fps stream).
                latSum = 0;
                latCount = 0;
                frames = 0;
                bytes = 0;
                lastReport = System.currentTimeMillis();
            }

            long now = System.currentTimeMillis();
            if (now - lastReport >= 2000) {
                long secs = Math.max(now - lastReport, 1);
                // Correct accumulated clock drift before reporting, so the number
                // means "how fast is the pipeline" rather than "how long have we
                // been connected".
                // A whole connection of negative samples means the handshake
                // offset is wrong, not that frames arrive before they are sent.
                // Correct it in one go and start the drift reference over.
                // The old cap was 20 ms per window, which never catches up
                // when the handshake lands more than that the wrong side:
                // every window corrects another 20 ms, the samples stay
                // negative, and the overlay reads 0 ms for the whole session.
                if (latMinAll != Long.MAX_VALUE && latMinAll < -3000L) {
                    long fix = Math.max(latMinAll, -2000000L);
                    clockSkewUs += fix;
                    decoder.setClockSkew(clockSkewUs);
                    decoder.clearLatency();
                    clockFixed = true;
                    Log.i(TAG, "clock fix: frames arrived " + (fix / 1000.0)
                            + " ms before they were sent, offset corrected");
                    latMinAll = Long.MAX_VALUE;
                    latFloorUs = Long.MIN_VALUE;
                    latMin = Long.MAX_VALUE;
                    // Report nothing this window: everything in it predates
                    // the corrected offset.  Wait another two seconds and
                    // publish a number that was measured with the right clock.
                    latSum = 0;
                    latCount = 0;
                    frames = 0;
                    bytes = 0;
                    lastReport = now;
                    continue;
                }
                if (latMin != Long.MAX_VALUE) {
                    if (latFloorUs == Long.MIN_VALUE) {
                        latFloorUs = latMin;
                    } else {
                        long excess = latMin - latFloorUs;
                        if (Math.abs(excess) > DRIFT_CAP_US) {
                            // Too big to be drift: the pipeline really did change.
                            // Take the new level as the reference.
                            latFloorUs = latMin;
                        } else if (Math.abs(excess) > DRIFT_MIN_US) {
                            clockSkewUs += excess;
                            // The decoder measures the *same* wire-to-glass time
                            // for the overlay, against its own copy of the
                            // offset.  Correcting only this side left the two
                            // copies drifting apart at the crystal rate: the
                            // overlay kept climbing (measured: 15 ms -> 43 ms in
                            // one session) while net_ms looked healthy, because
                            // net is computed here and the shown delay is
                            // computed there.
                            decoder.setClockSkew(clockSkewUs);
                            Log.i(TAG, "clock resync: the two clocks drifted "
                                    + (excess / 1000.0) + " ms, offset corrected");
                        }
                    }
                }
                Stats st = new Stats();
                st.width = w;
                st.height = h;
                st.fps = fps;
                st.streaming = true;
                st.streamFps = frames * 1000.0 / secs;
                // Frames actually put on screen, which is what "the fps of the
                // extended screen" means.  Received frames can be higher: the
                // decoder drops a unit when its input queue is full.
                long shownNow = decoder.renderedFrames();
                st.shownFps = (shownNow - shownPrev) * 1000.0 / secs;
                shownPrev = shownNow;
                st.mbps = bytes * 8.0 / 1000.0 / secs;
                // The overlay now shows the whole way: the host putting the
                // frame on the wire -> the frame on the glass.  The old number
                // stopped at "arrived in this process", which is why it read a
                // flattering 8 ms while the picture felt far later.
                // Median of the last few hundred frames, not the last sample:
                // one number that can be compared between builds.
                double shownMs = decoder.latencyP50Ms();
                st.latencyMs = shownMs >= 0 ? shownMs
                        : (latCount > 0 ? latSum / (double) latCount / 1000.0 : -1);
                st.latencyMaxMs = decoder.takeShownLatencyMaxMs();
                st.frames = frames;
                st.bytes = bytes;
                long dropNow = decoder.droppedOutputFrames();
                boolean dropping = dropNow > dropPrev;
                dropPrev = dropNow;
                st.catchingUp = dropping;
                // This is the number that matters: ms from the frame leaving
                // the encoder on the PC to the decoder handing it to the screen.
                reportCount++;
                if (reportCount % 5 == 0 || dropping) {
                    Log.i(TAG, "perf fps=" + Math.round(st.streamFps)
                            + " mbps=" + String.format(java.util.Locale.US, "%.2f", st.mbps)
                            + " latency_p50_ms=" + Math.round(st.latencyMs)
                            + " latency_p90_ms=" + Math.round(decoder.latencyP90Ms())
                            + " latency_max_ms=" + Math.round(st.latencyMaxMs)
                            + " dropped_out=" + decoder.droppedOutputFrames()
                            + " skipped=" + decoder.skipped()
                            + " net_ms=" + Math.round(decoder.transferMs())
                            + " dec_ms=" + Math.round(decoder.decodeMs())
                            + " iq_ms=" + Math.round(decoder.inputWaitMs())
                            + " codec_ms=" + Math.round(decoder.codecMs())
                            + " samples=" + latCount
                            + (dropping ? " (dropped decoded frames)" : ""));
                }
                stats(st);
                // Tell the host the same numbers, so its log can tell a phone
                // that receives nothing from one that decodes without ever
                // showing a frame.
                up("DXU1 " + Math.round(st.streamFps)
                        + " " + Math.round(st.shownFps)
                        + " " + Math.round(st.mbps * 1000)
                        + " " + Math.round(Math.max(st.latencyMs, 0)));
                status(w + "x" + h + "  " + Math.round(st.streamFps) + " fps", true);
                frames = 0;
                bytes = 0;
                latSum = 0;
                latCount = 0;
                latMin = Long.MAX_VALUE;
                lastReport = now;
            }
        }
    }

    private static int readIntLE(DataInputStream in) throws IOException {
        int b0 = in.read();
        int b1 = in.read();
        int b2 = in.read();
        int b3 = in.read();
        if ((b0 | b1 | b2 | b3) < 0) {
            throw new IOException("eof");
        }
        return b0 | (b1 << 8) | (b2 << 16) | (b3 << 24);
    }

    private static long readLongLE(DataInputStream in) throws IOException {
        long lo = readIntLE(in) & 0xFFFFFFFFL;
        long hi = readIntLE(in) & 0xFFFFFFFFL;
        return lo | (hi << 32);
    }
}
