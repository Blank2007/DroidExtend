package com.droidextend;

import java.util.ArrayList;
import java.util.List;

/**
 * In-memory state shared by the two phone-side interface shells (the casting
 * settings panel and the detailed settings page).
 *
 * <p>This is only enough for the HUD preview to be reviewable on one phone:
 * ticking an item in the detailed settings changes the read-out shown by the
 * panel.  Nothing here is persisted and nothing touches the stream — the real
 * preference wiring lands with the backend stage.
 *
 * <p>The read-out follows the formal {@link HudView} on the running cast:
 * small light text with no captions in front of the numbers.  The four
 * selectable items are therefore the elements of that read-out, not the old
 * "采集 / 发送 / 手机 / 上屏" metric names:
 *
 * <pre>
 * ● 2560 × 1600 · 显示 60 fps      (item 0: resolution and frame rate)
 *   6.25 Mbps · 6 ms               (items 1 and 2: bitrate, latency)
 *   NVENC VBR Q18                  (item 3: encoder / quality)
 * </pre>
 *
 * The dot is the latency indicator; its colour comes from
 * {@link #hudDotColor()} using the same thresholds as HudView.
 */
final class ShellState {

    /** Labels of the four read-out groups, in the order they appear in the HUD. */
    static final String[] HUD_NAMES = {
            "分辨率与帧率", "码率", "延迟", "编码信息"
    };

    /** Sample latency in ms; drives the status-dot colour. */
    static final int SAMPLE_LATENCY_MS = 6;

    /**
     * Sample values for the shell, one per editable group, in the layout the
     * formal HudView prints them.  {@link #hudText()} and the previews on both
     * screens are built from exactly these strings.
     */
    static final String[] HUD_SAMPLES = {
            "2560 × 1600 · 显示 60 fps", "6.25 Mbps", SAMPLE_LATENCY_MS + " ms", "NVENC VBR Q18"
    };

    static final int HUD_SIZE = 0;
    static final int HUD_BITRATE = 1;
    static final int HUD_LATENCY = 2;
    static final int HUD_ENCODER = 3;

    static final int HUD_ITEMS = 4;

    static boolean hudOn = true;
    static final boolean[] hudItems = {true, true, true, true};

    private ShellState() {
    }

    /**
     * The rows the HUD would print right now, in formal order: the primary
     * line (size and frame rate), the secondary line (bitrate, latency — joined
     * with the same " · " separator HudView uses) and the encoder note.
     *
     * <p>Rows with nothing selected are dropped, and rows close up, so
     * unticking one item removes just that read-out.  An empty array means
     * there is nothing to show (the HUD is off or every item is unticked).
     */
    static String[] hudLines() {
        if (!hudOn) {
            return new String[0];
        }
        List<String> out = new ArrayList<String>(3);
        if (hudItems[HUD_SIZE]) {
            out.add(HUD_SAMPLES[HUD_SIZE]);
        }
        StringBuilder line = new StringBuilder();
        if (hudItems[HUD_BITRATE]) {
            line.append(HUD_SAMPLES[HUD_BITRATE]);
        }
        if (hudItems[HUD_LATENCY]) {
            if (line.length() > 0) {
                line.append(" · ");
            }
            line.append(HUD_SAMPLES[HUD_LATENCY]);
        }
        if (line.length() > 0) {
            out.add(line.toString());
        }
        if (hudItems[HUD_ENCODER]) {
            out.add(HUD_SAMPLES[HUD_ENCODER]);
        }
        return out.toArray(new String[out.size()]);
    }

    /**
     * The read-out as plain text: the primary row prefixed with the "●" status
     * dot, supporting rows on their own lines.  Empty when the whole HUD is off
     * or nothing is ticked.
     */
    static String hudText() {
        String[] lines = hudLines();
        if (lines.length == 0) {
            return "";
        }
        StringBuilder sb = new StringBuilder("● ");
        sb.append(lines[0]);
        for (int i = 1; i < lines.length; i++) {
            sb.append('\n').append(lines[i]);
        }
        return sb.toString();
    }

    /**
     * Colour of the leading status dot for the sample latency — the same
     * green / amber / red thresholds HudView.latencyColor() uses (18 ms and
     * 40 ms).
     */
    static int hudDotColor() {
        if (SAMPLE_LATENCY_MS <= 18) {
            return 0xFF3FD1A5;
        }
        if (SAMPLE_LATENCY_MS <= 40) {
            return 0xFFE0A93B;
        }
        return 0xFFE06C65;
    }
}
