package com.droidextend;

/**
 * Process-local rate limiter for automatic update checks that are triggered
 * by a new connection.  Pure Java on purpose (no Android types) so the rule
 * can be exercised by a plain JVM test.
 *
 * <p>Rule: at most one automatic check per {@link #INTERVAL_MS} (10 minutes)
 * inside one process.  The clock is monotonic ({@code SystemClock.elapsedRealtime()}
 * on Android).  A timestamp older than the recorded baseline is treated as
 * "still cooling down" rather than as a new window: two transports can connect
 * at almost the same moment, and a thread that sampled the clock earlier must
 * not slip past a check another thread has just started.
 *
 * <p>A fresh process starts with no history, so the first connection after the
 * app is launched always checks (when the user has not switched automatic
 * checks off).
 */
final class UpdateThrottle {

    /** Minimum gap between two connection-triggered automatic checks. */
    static final long INTERVAL_MS = 10L * 60L * 1000L;

    private boolean checked;
    private long lastMs;

    /**
     * Records {@code nowMs} and returns true when a check may start now;
     * returns false (without moving the baseline) while still cooling down.
     */
    synchronized boolean tryStart(long nowMs) {
        if (checked && (nowMs < lastMs || nowMs - lastMs < INTERVAL_MS)) {
            return false;
        }
        checked = true;
        lastMs = nowMs;
        return true;
    }

    /** Forgets the last check (used by tests; production code never needs it). */
    synchronized void reset() {
        checked = false;
        lastMs = 0L;
    }

    /** Milliseconds left before the next check may start; 0 when one may start now. */
    synchronized long remainingMs(long nowMs) {
        if (!checked) {
            return 0L;
        }
        if (nowMs < lastMs) {
            // Older sample than the baseline: conservatively report a full window.
            return INTERVAL_MS;
        }
        long left = INTERVAL_MS - (nowMs - lastMs);
        return left > 0L ? left : 0L;
    }
}
