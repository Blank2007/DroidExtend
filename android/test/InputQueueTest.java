package com.droidextend;

/**
 * Plain-JVM tests for {@link InputQueue}.
 *
 * <p>No JUnit, no Android: this file is compiled and run by CI with nothing but
 * a JDK, so the overflow rules are actually executed instead of merely
 * compiled. {@code android/src/com/droidextend/InputQueue.java} deliberately
 * depends on nothing outside {@code java.util} for exactly this reason.
 *
 * <p>Run: {@code java -cp <classes> com.droidextend.InputQueueTest}
 */
public final class InputQueueTest {

    private static int failed;

    public static void main(String[] args) {
        movesDoNotFillTheQueue();
        overflowReleasesInsteadOfDroppingOne();
        orderIsPreserved();
        moveBeforeDownStaysBefore();
        moveAfterUpStaysAfter();
        pacingHoldsPositionsBack();
        positionRidesAlongWithAnEvent();
        emptyAfterDrain();
        coordinatesArePackedLittleEndian();
        staleMoveIsOverwritten();
        if (failed != 0) {
            System.out.println("FAILED: " + failed + " check(s)");
            System.exit(1);
        }
        System.out.println("InputQueueTest: all checks passed");
    }

    // ---------------------------------------------------------------- cases

    /** A finger at 120 Hz must not be able to fill the queue with positions. */
    private static void movesDoNotFillTheQueue() {
        InputQueue q = new InputQueue();
        for (int i = 0; i < 5000; i++) {
            q.add(InputQueue.MOVE, i & 0xFFFF, 0, 0);
        }
        check(q.size() == 1, "5000 moves collapse to one pending position, got " + q.size());
        check(q.takeMergedMoves() == 4999, "4999 moves were overwritten");
        // One event still fits without any repair being owed.
        q.add(InputQueue.DOWN, 0, 0, 0);
        check(!q.releasePending(), "no repair is owed when nothing overflowed");
    }

    /** Full queue: the backlog goes, and a release is owed before anything else. */
    private static void overflowReleasesInsteadOfDroppingOne() {
        InputQueue q = new InputQueue();
        // A drag that never drains: press, then 256 events.
        q.add(InputQueue.DOWN, 100, 200, 0);
        for (int i = 1; i < InputQueue.MAX_EVENTS; i++) {
            q.add(InputQueue.SCROLL, 0, 0, 1);
        }
        check(q.size() == InputQueue.MAX_EVENTS, "queue is exactly full, got " + q.size());
        check(q.pressed(), "a finger is down");
        // The event that would have been 257th arrives.
        q.add(InputQueue.UP, 300, 400, 0);
        check(q.releasePending(), "overflow owes the PC a release");
        check(!q.pressed(), "the overflow clears the held-press state");
        check(q.takeDropped() == InputQueue.MAX_EVENTS, "the whole stale backlog was dropped");

        byte[] batch = q.drain(1000, 16);
        check(batch != null, "a batch comes out");
        int[] acts = actions(batch);
        check(acts.length == 2, "release + the event that arrived, got " + acts.length);
        check(acts[0] == InputQueue.UP, "the repair release goes first, got action " + acts[0]);
        check(acts[1] == InputQueue.UP, "the new UP follows, got action " + acts[1]);
        // The release is aimed at the last known position, not at 0,0.
        check(coordX(batch, 0) == 300 && coordY(batch, 0) == 400,
                "release happens where the finger last was");
        check(!q.releasePending(), "the repair is only owed once");
    }

    /** DOWN-MOVE-MOVE-UP must not come out as MOVE-DOWN-UP. */
    private static void orderIsPreserved() {
        InputQueue q = new InputQueue();
        q.add(InputQueue.DOWN, 10, 10, 0);
        q.add(InputQueue.MOVE, 20, 20, 0);
        q.add(InputQueue.MOVE, 30, 30, 0);
        q.add(InputQueue.UP, 40, 40, 0);
        byte[] batch = q.drain(1000, 16);
        int[] acts = actions(batch);
        check(acts.length == 3, "down, newest move, up -- got " + acts.length);
        check(acts[0] == InputQueue.DOWN && acts[1] == InputQueue.MOVE && acts[2] == InputQueue.UP,
                "order is DOWN, MOVE, UP");
        check(coordX(batch, 1) == 30 && coordY(batch, 1) == 30, "only the newest position survives");
    }

    /** A position that arrived before the press belongs before it. */
    private static void moveBeforeDownStaysBefore() {
        InputQueue q = new InputQueue();
        q.add(InputQueue.MOVE, 5, 6, 0);
        q.add(InputQueue.DOWN, 7, 8, 0);
        int[] acts = actions(q.drain(1000, 16));
        check(acts.length == 2 && acts[0] == InputQueue.MOVE && acts[1] == InputQueue.DOWN,
                "move before down keeps its place");
    }

    /** A position after the release belongs after it: a click must stay a click. */
    private static void moveAfterUpStaysAfter() {
        InputQueue q = new InputQueue();
        q.add(InputQueue.DOWN, 1, 1, 0);
        q.add(InputQueue.UP, 2, 2, 0);
        q.add(InputQueue.MOVE, 3, 3, 0);
        int[] acts = actions(q.drain(1000, 16));
        check(acts.length == 3 && acts[0] == InputQueue.DOWN && acts[1] == InputQueue.UP
                && acts[2] == InputQueue.MOVE, "move after up keeps its place");
    }

    /** Positions are paced; a position alone waits for its turn. */
    private static void pacingHoldsPositionsBack() {
        InputQueue q = new InputQueue();
        q.add(InputQueue.MOVE, 1, 1, 0);
        check(q.drain(1000, 16) != null, "the first position goes out at once");
        q.add(InputQueue.MOVE, 2, 2, 0);
        check(q.drain(1005, 16) == null, "5 ms later it is still too early");
        check(q.waitMs(1005, 16) == 11, "the worker is told to sleep 11 ms");
        check(q.drain(1016, 16) != null, "16 ms later it goes");
    }

    /** An event that goes out anyway carries the newest position with it. */
    private static void positionRidesAlongWithAnEvent() {
        InputQueue q = new InputQueue();
        q.add(InputQueue.MOVE, 1, 1, 0);
        q.drain(1000, 16);
        q.add(InputQueue.MOVE, 9, 9, 0);
        q.add(InputQueue.UP, 9, 9, 0);
        byte[] batch = q.drain(1002, 16);   // 2 ms: not due on its own
        int[] acts = actions(batch);
        check(acts.length == 2 && acts[0] == InputQueue.MOVE && acts[1] == InputQueue.UP,
                "the position rides on the batch");
    }

    /** Nothing left over after a drain that took everything. */
    private static void emptyAfterDrain() {
        InputQueue q = new InputQueue();
        check(q.isEmpty(), "a new queue is empty");
        q.add(InputQueue.DOWN, 1, 1, 0);
        check(!q.isEmpty(), "a queued event is not empty");
        q.drain(1000, 16);
        check(q.isEmpty(), "nothing is left after the drain");
        check(q.waitMs(1000, 16) == 400, "an idle queue sleeps 400 ms");
    }

    private static void coordinatesArePackedLittleEndian() {
        byte[] rec = InputQueue.pack(InputQueue.MOVE, 0x1234, 0x5678, 0x9ABCDEF0);
        check((rec[1] & 0xFF) == 0x34 && (rec[2] & 0xFF) == 0x12, "x is little endian");
        check((rec[3] & 0xFF) == 0x78 && (rec[4] & 0xFF) == 0x56, "y is little endian");
        check((rec[5] & 0xFF) == 0xF0 && (rec[8] & 0xFF) == 0x9A, "z is little endian");
    }

    /** A stale position is replaced by the newer one, and counted once per overwrite. */
    private static void staleMoveIsOverwritten() {
        InputQueue q = new InputQueue();
        q.add(InputQueue.MOVE, 1, 1, 0);
        q.add(InputQueue.MOVE, 2, 2, 0);
        q.add(InputQueue.MOVE, 3, 3, 0);
        check(q.takeMergedMoves() == 2, "two stale positions were overwritten");
        byte[] batch = q.drain(1000, 16);
        check(coordX(batch, 0) == 3, "the newest position is what goes out");
    }

    // -------------------------------------------------------------- helpers

    private static int[] actions(byte[] batch) {
        if (batch == null) {
            return new int[0];
        }
        int n = batch.length / InputQueue.SIZE;
        int[] out = new int[n];
        for (int i = 0; i < n; i++) {
            out[i] = batch[i * InputQueue.SIZE] & 0xFF;
        }
        return out;
    }

    private static int coordX(byte[] batch, int i) {
        int o = i * InputQueue.SIZE;
        return (batch[o + 1] & 0xFF) | ((batch[o + 2] & 0xFF) << 8);
    }

    private static int coordY(byte[] batch, int i) {
        int o = i * InputQueue.SIZE;
        return (batch[o + 3] & 0xFF) | ((batch[o + 4] & 0xFF) << 8);
    }

    private static void check(boolean ok, String what) {
        if (!ok) {
            failed++;
            System.out.println("FAIL: " + what);
        }
    }
}
