package com.droidextend;

/**
 * In-memory state shared by the two phone-side interface shells (the casting
 * settings panel and the detailed settings page).
 *
 * <p>This is only enough for the HUD preview to be reviewable on one phone:
 * ticking an item in the detailed settings changes the read-out shown by the
 * panel.  Nothing here is persisted and nothing touches the stream — the real
 * preference wiring lands with the backend stage.
 */
final class ShellState {

    /** Labels of the four read-out items, in the order they appear in the HUD. */
    static final String[] HUD_NAMES = {
            "采集帧率 (fps)", "发送码率 (Mbps)", "手机帧率 (fps)", "上屏延迟 (ms)"
    };

    /** Sample values for the shell: the HUD and its preview print the same text. */
    static final String[] HUD_SAMPLES = {
            "采集 60 fps", "发送 12.5 Mbps", "手机 60 fps", "上屏 18 ms"
    };

    private static final String HUD_GAP = "    ";

    static boolean hudOn = true;
    static final boolean[] hudItems = {true, true, true, true};

    private ShellState() {
    }

    /** The read-out for the enabled items; empty when the whole HUD is off. */
    static String hudText() {
        if (!hudOn) {
            return "";
        }
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < HUD_ITEMS; i++) {
            if (!hudItems[i]) {
                continue;
            }
            if (sb.length() > 0) {
                sb.append(HUD_GAP);
            }
            sb.append(HUD_SAMPLES[i]);
        }
        return sb.toString();
    }

    static final int HUD_ITEMS = 4;
}
