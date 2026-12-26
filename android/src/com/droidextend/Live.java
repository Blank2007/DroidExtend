package com.droidextend;

/**
 * Process-wide snapshot of the cast service, written by {@link MainActivity}'s
 * stream callbacks and read by the cast settings panel
 * ({@link CastPanelActivity}) and the detailed settings page.
 *
 * <p>Everything is volatile and only ever holds copies: readers poll it and
 * never touch StreamClient / VideoDecoder state directly. The writer runs on
 * the UI thread, so no lock is needed.
 */
final class Live {

    /** True while a picture is actually streaming. */
    static volatile boolean streaming;

    /** Latest status line from StreamClient (already localised). */
    static volatile String status = "";

    /** Encoder note from the PC handshake, e.g. "NVENC VBR Q18". */
    static volatile String note = "";

    /** Last stats report (a copy). Null until the first report. */
    static volatile Stats stats;

    /** True when the running session is over Wi-Fi. */
    static volatile boolean wireless;

    /** Peer shown to the user: PC host:port (wireless) or the USB serial. */
    static volatile String peer = "";

    /** True after a stream was up and the link dropped. */
    static volatile boolean linkLost;

    /** True between MainActivity.onCreate and onDestroy. */
    static volatile boolean active;

    /** Video geometry announced by the PC, 0 until the handshake finishes. */
    static volatile int videoW;
    static volatile int videoH;
    static volatile int videoFps;

    private Live() {
    }

    /** Clear the per-session fields; called when MainActivity starts afresh. */
    static void reset() {
        streaming = false;
        status = "";
        note = "";
        stats = null;
        linkLost = false;
        videoW = 0;
        videoH = 0;
        videoFps = 0;
    }
}
