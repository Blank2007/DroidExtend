package com.droidextend;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Plain-JVM checks for {@link UpdateThrottle}, the rate limiter behind
 * "check for updates when a PC connects".  No Android classes are touched.
 *
 * Run:
 *   javac -encoding UTF-8 -d out src/com/droidextend/UpdateThrottle.java test/UpdateThrottleTest.java
 *   java -ea -cp out com.droidextend.UpdateThrottleTest
 */
public final class UpdateThrottleTest {

    private static int checks;
    private static int failed;

    private static void check(String name, boolean ok) {
        checks++;
        if (!ok) {
            failed++;
            System.out.println("FAIL: " + name);
        }
    }

    private static void eq(String name, long expected, long actual) {
        checks++;
        if (expected != actual) {
            failed++;
            System.out.println("FAIL: " + name + " expected " + expected + " but was " + actual);
        }
    }

    public static void main(String[] args) throws Exception {
        eq("interval is ten minutes", 600000L, UpdateThrottle.INTERVAL_MS);

        UpdateThrottle t = new UpdateThrottle();
        eq("fresh: may start now", 0L, t.remainingMs(0L));
        eq("fresh: first start allowed", 1L, t.tryStart(0L) ? 1L : 0L);
        eq("fresh: full interval remaining", UpdateThrottle.INTERVAL_MS, t.remainingMs(0L));
        check("same instant blocked", !t.tryStart(0L));
        check("1 ms later blocked", !t.tryStart(1L));
        check("half way blocked", !t.tryStart(UpdateThrottle.INTERVAL_MS / 2));
        eq("remaining counts down", UpdateThrottle.INTERVAL_MS / 2, t.remainingMs(UpdateThrottle.INTERVAL_MS / 2));
        check("1 ms before expiry blocked", !t.tryStart(UpdateThrottle.INTERVAL_MS - 1));
        eq("1 ms before expiry remaining is 1", 1L, t.remainingMs(UpdateThrottle.INTERVAL_MS - 1));
        eq("blocked attempts do not move baseline", UpdateThrottle.INTERVAL_MS, t.remainingMs(0L));
        check("at expiry allowed", t.tryStart(UpdateThrottle.INTERVAL_MS));
        eq("baseline moved to expiry", UpdateThrottle.INTERVAL_MS, t.remainingMs(UpdateThrottle.INTERVAL_MS));
        check("right after expiry blocked again", !t.tryStart(UpdateThrottle.INTERVAL_MS + 1));
        check("second window expiry allowed", t.tryStart(2 * UpdateThrottle.INTERVAL_MS));

        // An older timestamp than the baseline (another thread sampled the clock earlier)
        // must NOT open a second check: it is treated as still cooling down.
        UpdateThrottle back = new UpdateThrottle();
        check("back: first start allowed", back.tryStart(5000L));
        check("back: older timestamp is blocked", !back.tryStart(1000L));
        eq("back: baseline unchanged", UpdateThrottle.INTERVAL_MS, back.remainingMs(5000L));
        eq("back: older sample reports a full window", UpdateThrottle.INTERVAL_MS, back.remainingMs(1000L));
        check("back: baseline still enforced", !back.tryStart(5000L + UpdateThrottle.INTERVAL_MS - 1));
        check("back: baseline expires", back.tryStart(5000L + UpdateThrottle.INTERVAL_MS));

        UpdateThrottle reset = new UpdateThrottle();
        check("reset: first start allowed", reset.tryStart(100L));
        check("reset: second blocked", !reset.tryStart(101L));
        reset.reset();
        eq("reset: remaining cleared", 0L, reset.remainingMs(101L));
        check("reset: allowed again", reset.tryStart(101L));

        // A storm of connection events inside one window yields exactly one check.
        UpdateThrottle storm = new UpdateThrottle();
        int allowed = 0;
        for (int i = 0; i < 500; i++) {
            if (storm.tryStart(1_000_000L + i)) {
                allowed++;
            }
        }
        eq("500 events in one window -> one check", 1L, allowed);

        // Concurrent callers (e.g. two transports connecting at once): exactly one wins.
        final UpdateThrottle shared = new UpdateThrottle();
        final int threads = 16;
        final CountDownLatch ready = new CountDownLatch(threads);
        final CountDownLatch go = new CountDownLatch(1);
        final CountDownLatch done = new CountDownLatch(threads);
        final AtomicInteger winners = new AtomicInteger();
        for (int i = 0; i < threads; i++) {
            final long now = 42_000L + i; // all within the same window
            new Thread(new Runnable() {
                @Override
                public void run() {
                    ready.countDown();
                    try {
                        go.await();
                    } catch (InterruptedException ignored) {
                        Thread.currentThread().interrupt();
                    }
                    if (shared.tryStart(now)) {
                        winners.incrementAndGet();
                    }
                    done.countDown();
                }
            }, "throttle-" + i).start();
        }
        ready.await(5, TimeUnit.SECONDS);
        go.countDown();
        done.await(5, TimeUnit.SECONDS);
        eq("16 concurrent connects -> one check", 1L, winners.get());

        System.out.println("UpdateThrottleTest: " + (checks - failed) + "/" + checks + " passed");
        if (failed > 0) {
            System.exit(1);
        }
    }
}
