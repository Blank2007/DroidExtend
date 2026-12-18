package com.droidextend;

/**
 * Scroll normalisation shared by the touch path and the JVM tests.
 *
 * The host turns 40 scroll units into one wheel notch (host/touch.py and
 * rust/dx-input agree); the unit is meant to be stream pixels so equal finger
 * motion scrolls the same distance horizontally and vertically on every
 * device. The 2.4.9 client multiplied only the horizontal centroid by the
 * stream aspect ratio, which made horizontal scrolling aspect times faster
 * than vertical (1.6x for a 2560x1600 desktop) while the vertical delta stayed
 * in raw view pixels. Both axes now use the same scale: the video surface
 * always shows the whole picture at its aspect ratio (letterboxed or cropped),
 * so one view pixel is videoWidth/viewWidth stream pixels on both axes.
 */
public final class TouchMath {

    private TouchMath() {
    }

    /**
     * Stream pixels per view pixel for scroll deltas. Falls back to 1 before
     * the first video size is known (or for a bogus layout width).
     */
    public static float scrollScale(int videoWidth, int viewWidth) {
        if (videoWidth <= 0 || viewWidth <= 0) {
            return 1f;
        }
        return videoWidth / (float) viewWidth;
    }

    /** Convert one axis of a two-finger centroid move into stream pixels. */
    public static float scrollDelta(float viewDelta, int videoWidth, int viewWidth) {
        return viewDelta * scrollScale(videoWidth, viewWidth);
    }

    /** Average of the two fingers' coordinate on one axis (view pixels). */
    public static float centroid(float a, float b) {
        return (a + b) * 0.5f;
    }
}
