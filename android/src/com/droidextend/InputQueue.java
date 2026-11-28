package com.droidextend;

import java.io.ByteArrayOutputStream;
import java.util.ArrayDeque;

/**
 * The queue between the touch screen and the adb tunnel.
 *
 * <p>Two rules, and both are about what a dropped record costs:
 *
 * <ul>
 *   <li>A position is not an event. Only the newest one matters, so positions
 *       never take a slot in the queue: they collapse into {@link #move} and the
 *       older ones are overwritten. The wire never sees a stale position, and a
 *       120 Hz panel cannot fill anything up.
 *   <li>Down, up, scroll, right click and notice are events. Dropping one
 *       changes what the PC does -- a lost UP leaves the button held down on
 *       Windows, a lost DOWN makes the rest of the gesture meaningless -- so
 *       they are never dropped one at a time. If the queue is full the whole
 *       backlog is stale by definition (the tunnel has been unusable for
 *       several seconds), and the honest repair is to throw the backlog away
 *       and tell the PC to release whatever it believes is held, which
 *       {@link #drain(long, long)} puts at the front of the next batch.
 * </ul>
 *
 * <p>A position keeps its place in the gesture even though it has no slot: each
 * {@link #move} remembers how many events had been queued when it arrived, and
 * {@link #drain(long, long)} writes it exactly there, so DOWN-MOVE-UP does not
 * come out as MOVE-DOWN-UP (that would break the PC's double-click state
 * machine).
 *
 * <p>Not thread safe: the caller owns the lock. Everything here is plain Java so
 * {@code android/test/InputQueueTest.java} can run it on an ordinary JVM -- that
 * is the only way CI can prove the overflow rules actually hold.
 */
public final class InputQueue {

    public static final int DOWN = 1;
    public static final int MOVE = 2;
    public static final int UP = 3;
    public static final int SCROLL = 4;
    public static final int RCLICK = 5;
    /** Not input at all: the phone telling the PC something happened to it. */
    public static final int NOTICE = 6;

    /** Bytes per record: action, x, y, z -- see InputClient for the layout. */
    public static final int SIZE = 9;

    /** Events the queue may hold before the backlog is declared stale. */
    public static final int MAX_EVENTS = 256;

    private final ArrayDeque<byte[]> events = new ArrayDeque<byte[]>();

    /** Newest position that has not gone out yet, or null. */
    private byte[] move;
    /** Events queued before {@link #move} arrived, so it can be written in place. */
    private long moveSeq;
    /** Events queued so far, and events already written out. */
    private long seqIn;
    private long seqOut;
    /** When a position last left. Zero means none has. */
    private long lastMoveAt;
    /** Where the last record pointed, so a repair can release in the right place. */
    private int lastX;
    private int lastY;
    /** The last event taken was a DOWN, so a finger may be down on the PC. */
    private boolean pressed;
    /** The PC has to be told to let go before the next gesture. */
    private boolean releaseWanted;

    /** Events thrown away by an overflow, for the log. Cleared by takeDropped(). */
    private int dropped;
    /** Positions overwritten before they could go out, for the log. */
    private int mergedMoves;

    public void add(int action, int x, int y, int z) {
        lastX = x;
        lastY = y;
        if (action == MOVE) {
            if (move != null) {
                mergedMoves++;
            }
            move = pack(action, x, y, z);
            moveSeq = seqIn;
            return;
        }
        if (events.size() >= MAX_EVENTS) {
            // The tunnel has not drained for a long time. Dropping just the
            // oldest record would almost certainly drop something that matters
            // -- the UP that ends a drag, or the DOWN the rest belongs to --
            // and leave a half-applied gesture on the PC. Drop the lot and ask
            // for one release first.
            dropped += events.size();
            events.clear();
            releaseWanted = true;
            pressed = false;
        }
        events.add(pack(action, x, y, z));
        seqIn++;
        if (action == DOWN) {
            pressed = true;
        } else if (action == UP) {
            pressed = false;
        }
    }

    public boolean isEmpty() {
        return events.isEmpty() && move == null && !releaseWanted;
    }

    public int size() {
        return events.size() + (move == null ? 0 : 1) + (releaseWanted ? 1 : 0);
    }

    /** A release is owed to the PC before the next gesture. */
    public boolean releasePending() {
        return releaseWanted;
    }

    /** A finger may still be down on the PC. */
    public boolean pressed() {
        return pressed;
    }

    /** Milliseconds the worker may sleep before this queue has anything to say. */
    public long waitMs(long now, long moveIntervalMs) {
        if (releaseWanted || !events.isEmpty()) {
            return 0;
        }
        if (move == null) {
            return 400;
        }
        long left = moveIntervalMs - (now - lastMoveAt);
        return left < 1 ? 1 : left;
    }

    /**
     * Take everything that is due and hand it back as one buffer.
     *
     * <p>Runs of positions collapse to the newest one, because a position is
     * absolute: every earlier one in the same batch is stale, and the PC would
     * only re-inject it while the next batch waits. Everything else keeps its
     * order, and the position is written where it belongs in that order.
     *
     * <p>A position only goes out when it is due, or as a free passenger on a
     * batch that is going out anyway.
     *
     * @return the bytes to write, or null when nothing is due yet
     */
    public byte[] drain(long now, long moveIntervalMs) {
        boolean moveDue = move != null && now - lastMoveAt >= moveIntervalMs;
        if (events.isEmpty() && !moveDue && !releaseWanted) {
            return null;
        }
        ByteArrayOutputStream out = new ByteArrayOutputStream(64);
        if (releaseWanted) {
            // First, let go of whatever the PC thinks is held. Doing this
            // before the new gesture means a lost UP can never leave a drag
            // loop running.
            out.write(pack(UP, lastX, lastY, 0), 0, SIZE);
            releaseWanted = false;
            pressed = false;
        }
        while (!events.isEmpty()) {
            byte[] rec = events.poll();
            if (move != null && moveSeq <= seqOut) {
                out.write(move, 0, SIZE);
                move = null;
                lastMoveAt = now;
            }
            out.write(rec, 0, SIZE);
            seqOut++;
        }
        if (move != null && (moveDue || out.size() > 0)) {
            out.write(move, 0, SIZE);
            move = null;
            lastMoveAt = now;
        }
        return out.size() == 0 ? null : out.toByteArray();
    }

    /** How many events an overflow has thrown away since the last call. */
    public int takeDropped() {
        int n = dropped;
        dropped = 0;
        return n;
    }

    /** How many stale positions were overwritten since the last call. */
    public int takeMergedMoves() {
        int n = mergedMoves;
        mergedMoves = 0;
        return n;
    }

    /** Drop everything without touching the PC -- used when the channel is going away. */
    public void clear() {
        events.clear();
        move = null;
        releaseWanted = false;
        pressed = false;
    }

    static byte[] pack(int action, int x, int y, int z) {
        byte[] rec = new byte[SIZE];
        rec[0] = (byte) (action & 0xFF);
        rec[1] = (byte) (x & 0xFF);
        rec[2] = (byte) ((x >> 8) & 0xFF);
        rec[3] = (byte) (y & 0xFF);
        rec[4] = (byte) ((y >> 8) & 0xFF);
        rec[5] = (byte) (z & 0xFF);
        rec[6] = (byte) ((z >> 8) & 0xFF);
        rec[7] = (byte) ((z >> 16) & 0xFF);
        rec[8] = (byte) ((z >> 24) & 0xFF);
        return rec;
    }
}
