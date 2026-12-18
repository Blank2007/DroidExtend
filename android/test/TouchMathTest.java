package com.droidextend;

/** Plain-JVM checks for scroll normalisation. */
public final class TouchMathTest {

    private static int checks;
    private static int failed;

    private static void check(boolean ok, String name) {
        checks++;
        if (!ok) {
            failed++;
            System.out.println("FAIL " + name);
        }
    }

    private static void near(float got, float want, float eps, String name) {
        check(Math.abs(got - want) <= eps, name + " (got " + got + " want " + want + ")");
    }

    public static void main(String[] args) {
        // 2560x1600 desktop on a 3200x2136 panel: cover-mode view is 3418x2136,
        // so one view pixel is 2560/3418 stream pixels on BOTH axes.
        float k = TouchMath.scrollScale(2560, 3418);
        near(k, 2560f / 3418f, 1e-6f, "video/view scale");
        near(TouchMath.scrollScale(1600, 2136), k, 2e-4f, "height gives same scale");
        near(TouchMath.scrollDelta(100f, 2560, 3418), 100f * k, 1e-4f, "dx scaled");
        near(TouchMath.scrollDelta(-40f, 2560, 3418), -40f * k, 1e-4f, "negative delta");

        // Equal view movement must scroll the same amount on both axes.
        float dx = TouchMath.scrollDelta(25f, 2560, 3418);
        float dy = TouchMath.scrollDelta(25f, 1600, 2136);
        check(Math.abs(dx) > 0f && Math.abs(dy) > 0f, "non-zero");
        check(Math.abs(Math.abs(dx) - Math.abs(dy)) < 0.1f, "equal axes");
        // The 2.4.9 bug scaled X by the aspect ratio: 1.6x in this layout.
        check(Math.abs(TouchMath.scrollDelta(25f, 2560, 3418) - 25f * 1.6f) > 10f,
                "no longer aspect-scaled");

        // Degenerate layouts fall back to 1:1 view pixels.
        near(TouchMath.scrollScale(0, 1000), 1f, 0f, "unknown video size");
        near(TouchMath.scrollScale(2560, 0), 1f, 0f, "zero view width");
        near(TouchMath.scrollScale(-1, -1), 1f, 0f, "negative");
        near(TouchMath.scrollDelta(7f, 0, 1000), 7f, 0f, "fallback delta");

        // Portrait / contain mode: 2560-wide desktop fitted into a 2136-wide view.
        near(TouchMath.scrollScale(2560, 2136), 2560f / 2136f, 1e-5f, "contain scale");
        // A 1080-wide phone showing the same desktop.
        near(TouchMath.scrollScale(2560, 1080), 2560f / 1080f, 1e-5f, "phone scale");

        near(TouchMath.centroid(10f, 30f), 20f, 0f, "centroid");
        near(TouchMath.centroid(-5f, 5f), 0f, 0f, "centroid negative");

        if (failed > 0) {
            System.out.println("TouchMathTest: " + (checks - failed) + "/" + checks + " passed, " + failed + " FAILED");
            System.exit(1);
        }
        System.out.println("TouchMathTest: " + checks + "/" + checks + " passed");
    }
}
