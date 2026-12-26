package com.droidextend;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.view.MotionEvent;
import android.view.View;

import java.util.Locale;

/**
 * The overlay: a couple of lines of small light text, plus a draggable button.
 *
 * This started life as a 370dp panel with a background, a separator and five
 * label/value rows.  It was accurate and completely in the way: a solid block
 * covering the top-left corner of the desktop, which is exactly where Windows
 * puts window titles and menus.  It is now the shape every remote-desktop app
 * settles on -- small, light, shadowed text that reads over any wallpaper and
 * hides nothing:
 *
 *      ● 2560 × 1600 · 60 fps
 *        6.25 Mbps · 6 ms
 *        NVENC VBR Q18
 *
 * There is no layout XML behind this.  Everything is painted in onDraw with
 * pre-built Paints, because the numbers change twice a second and inflating or
 * re-laying-out views at that rate on top of a video decoder is how you turn
 * "60 fps" into "48 fps".
 *
 * The button can be dragged anywhere and remembers where it was put, because
 * "top-right" is not the same corner for everyone -- and it is the only way back
 * into the settings once the read-out is hiding something.  Touches that are
 * not the button fall through to the video surface, so the desktop stays
 * clickable.
 */
public class HudView extends View {

    public interface Listener {
        void onGear();
        /** The button was dragged; fractions are 0..1 of the view. */
        void onGearMoved(float fx, float fy);
    }

    private final Paint textPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint subPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint shadowPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint dotPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gearPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gearBgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gearPressBg = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gearEdgePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint centrePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint centreSubPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    /**
     * Button sizes in dp, in the order the settings cycle through them.
     *
     * One size cannot fit both a 6 inch phone held in the hand and a 13 inch
     * tablet on a stand, so the size is a preference now; index 1 is the 21dp
     * the button always had.
     */
    public static final float[] GEAR_DP = {18f, 21f, 26f, 32f};
    private float gearDp = GEAR_DP[1];

    private final float d;
    private final int cText;
    private final int cDim;
    private final int cGood;
    private final int cWarn;
    private final int cBad;
    private final int cShadow;

    private Listener listener;
    private Stats stats = new Stats();
    private String note = "";
    // Empty means "say the default": the text is picked at draw time so it is
    // already in whatever language the user chose.
    private String status = "";
    private boolean streaming;
    private boolean panelWanted = true;
    private boolean gearShown = true;
    private boolean everConnected;
    // One flag per readout, in the order of Prefs.HUD_*: resolution/fps,
    // bitrate, latency, encoder note.  All on until the user says otherwise.
    private boolean[] items = {true, true, true, true};
    // Wireless sessions get their own waiting hint: there is no cable to plug.
    private boolean wireless;

    // Button position, as a fraction of the view, remembered across runs.
    private float gearFx = 1f;
    private float gearFy = 0f;
    private float gearCx;
    private float gearCy;
    private float gearR;
    private float downX;
    private float downY;
    private final float dragSlop;
    private float dragDx;
    private float dragDy;
    private boolean dragging;
    private boolean moved;

    public HudView(Context ctx) {
        super(ctx);
        d = getResources().getDisplayMetrics().density;
        cText = getResources().getColor(R.color.hud_light);
        cDim = getResources().getColor(R.color.hud_light_dim);
        cGood = getResources().getColor(R.color.hud_good);
        cWarn = getResources().getColor(R.color.hud_warn);
        cBad = getResources().getColor(R.color.hud_bad);
        cShadow = getResources().getColor(R.color.hud_shadow);

        textPaint.setColor(cText);
        textPaint.setTextSize(sp(12));
        textPaint.setTypeface(android.graphics.Typeface.create("sans-serif-medium",
                android.graphics.Typeface.NORMAL));
        subPaint.setColor(cDim);
        subPaint.setTextSize(sp(10.5f));
        shadowPaint.setColor(cShadow);
        shadowPaint.setTextSize(sp(12));
        shadowPaint.setTypeface(android.graphics.Typeface.create("sans-serif-medium",
                android.graphics.Typeface.NORMAL));
        dotPaint.setStyle(Paint.Style.FILL);

        gearPaint.setColor(cText);
        gearPaint.setStyle(Paint.Style.STROKE);
        gearPaint.setStrokeCap(Paint.Cap.ROUND);
        // The button sits on live video, so it keeps a translucent fill -- but
        // a neutral charcoal rather than the old blue-black, and a hairline
        // edge so it reads as a control instead of a smudge.
        gearBgPaint.setColor(0x800E0F12);
        gearBgPaint.setStyle(Paint.Style.FILL);
        gearPressBg.setColor(0xB30E0F12);
        gearPressBg.setStyle(Paint.Style.FILL);
        gearEdgePaint.setStyle(Paint.Style.STROKE);
        gearEdgePaint.setStrokeWidth(dp(1));

        centrePaint.setColor(cText);
        centrePaint.setTextSize(sp(19));
        centrePaint.setTypeface(android.graphics.Typeface.create("sans-serif-medium",
                android.graphics.Typeface.NORMAL));
        centrePaint.setTextAlign(Paint.Align.CENTER);
        centreSubPaint.setColor(cDim);
        centreSubPaint.setTextSize(sp(14));
        centreSubPaint.setTextAlign(Paint.Align.CENTER);
        // The same threshold the system uses to tell a tap from a scroll.  The
        // old 9dp was measured from the button centre instead of from the
        // finger's own landing point, so a tap that landed anywhere but the
        // middle counted as movement before the finger had moved at all.
        dragSlop = Math.max(dp(8f), android.view.ViewConfiguration.get(ctx)
                .getScaledTouchSlop());
    }

    private float dp(float v) {
        return v * d;
    }

    private float sp(float v) {
        return v * getResources().getDisplayMetrics().scaledDensity;
    }

    public void setListener(Listener l) {
        listener = l;
    }

    /**
     * Button size, 0 (small) to 3 (extra large).  Out of range values clamp.
     *
     * The hit area is never smaller than the ink, and never smaller than a
     * finger: see onGear().
     */
    public void setGearSize(int level) {
        int i = level < 0 ? 0 : (level >= GEAR_DP.length ? GEAR_DP.length - 1 : level);
        gearDp = GEAR_DP[i];
        gearR = dp(gearDp);
        layoutGear();
        invalidate();
    }

    public void setPanelWanted(boolean on) {
        panelWanted = on;
        invalidate();
    }

    /** Choose which readouts are shown; missing entries default to on. */
    public void setHudItems(boolean[] on) {
        boolean[] next = new boolean[Prefs.HUD_ITEMS];
        for (int i = 0; i < next.length; i++) {
            next[i] = on == null || i >= on.length || on[i];
        }
        items = next;
        invalidate();
    }

    /** True while the session runs over Wi-Fi rather than the USB cable. */
    public void setWireless(boolean on) {
        if (wireless != on) {
            wireless = on;
            invalidate();
        }
    }

    /**
     * Hide the button itself.
     *
     * The settings sheet already covers the picture with its own scrim, and a
     * button floating above that scrim at full brightness reads as something
     * you can still press -- it cannot be, because the sheet is in the way.
     */
    public void setGearShown(boolean on) {
        gearShown = on;
        invalidate();
    }

    /** Place the button: fractions of the view, 0..1. */
    public void setGearFraction(float fx, float fy) {
        gearFx = clamp01(fx);
        gearFy = clamp01(fy);
        layoutGear();
        invalidate();
    }

    public float gearFractionX() {
        return gearFx;
    }

    public float gearFractionY() {
        return gearFy;
    }

    private static float clamp01(float v) {
        return v < 0f ? 0f : (v > 1f ? 1f : v);
    }

    public void setStatus(String s, boolean isStreaming) {
        status = s == null ? "" : s;
        streaming = isStreaming;
        if (isStreaming) {
            everConnected = true;
        }
        invalidate();
    }

    public void setNote(String n) {
        note = n == null ? "" : n;
        invalidate();
    }

    public void setStats(Stats s) {
        stats = s;
        invalidate();
    }

    private int latencyColor() {
        if (stats.latencyMs < 0) {
            return cDim;
        }
        if (stats.latencyMs <= 18) {
            return cGood;
        }
        if (stats.latencyMs <= 40) {
            return cWarn;
        }
        return cBad;
    }

    private String line1() {
        String size = stats.width > 0
                ? String.format(Locale.US, "%d × %d", stats.width, stats.height) : "—";
        // The first fps is what is actually on the screen -- frames the decoder
        // handed to the surface.  When the decoder is saturated it drops units,
        // so received frames can be higher; that difference is the whole reason
        // the picture can look choppier than the configured rate suggests, so it
        // is shown rather than hidden.
        double shown = stats.shownFps > 0 ? stats.shownFps : stats.streamFps;
        if (shown > 0) {
            // "显示" is deliberate: this is the rate frames actually reach the
            // screen at, not the rate they arrive at.
            size += String.format(Locale.US, " · 显示 %.0f fps", shown);
        }
        if (stats.streamFps > shown + 1.0) {
            size += String.format(Locale.US, "（收 %.0f）", stats.streamFps);
        }
        if (stats.screenHz > 0) {
            // The stream rate and the panel rate are different numbers on
            // purpose: 60 fps of video on a 120 Hz screen is normal.  Without
            // this the overlay's "fps" reads like a claim about the display.
            size += String.format(Locale.US, "（屏 %.0f Hz）", stats.screenHz);
        }
        return size;
    }

    @Override
    protected void onSizeChanged(int w, int h, int ow, int oh) {
        super.onSizeChanged(w, h, ow, oh);
        gearR = dp(gearDp);
        layoutGear();
    }

    private void layoutGear() {
        float m = dp(9) + gearR;
        float x = m + clamp01(gearFx) * Math.max(0f, getWidth() - 2 * m);
        float y = m + clamp01(gearFy) * Math.max(0f, getHeight() - 2 * m);
        gearCx = x;
        gearCy = y;
    }

    @Override
    protected void onDraw(Canvas c) {
        super.onDraw(c);

        if (streaming) {
            if (panelWanted) {
                drawReadout(c);
            }
        } else if (everConnected) {
            // The link is gone or reconnecting.  Whatever the last statistics
            // said is stale now, so only the state is shown -- in the middle of
            // the screen where it cannot be mistaken for live numbers.
            if (panelWanted) {
                drawState(c);
            }
        } else {
            drawWaiting(c);
        }
        if (gearShown) {
            drawGear(c);
        }
    }

    /**
     * The read-out: small light text with a hard shadow, no panel.
     *
     * The shadow is drawn as four offset copies of the glyphs rather than
     * setShadowLayer, which silently does nothing on a hardware-accelerated
     * canvas on some devices -- and a read-out you cannot read over a bright
     * wallpaper is worse than no read-out.
     */
    private void drawReadout(Canvas c) {
        float x = dp(12);
        float y = dp(16) + textPaint.getTextSize();
        float gap = dp(17);

        // status dot
        float dotR = dp(3.4f);
        int col = items[Prefs.HUD_LATENCY] ? latencyColor() : cGood;
        dotPaint.setColor(col);
        c.drawCircle(x + dotR, y - textPaint.getTextSize() * 0.3f, dotR, dotPaint);
        if (stats.catchingUp) {
            dotPaint.setColor(cWarn);
            c.drawCircle(x + dp(9) + dotR, y - textPaint.getTextSize() * 0.3f, dotR, dotPaint);
        }

        float tx = x + dotR * 2 + dp(6);
        int line = 0;
        if (items[Prefs.HUD_RESOLUTION]) {
            drawShadowed(c, line1(), tx, y + gap * line, line == 0 ? textPaint : subPaint);
            line++;
        }
        String rates = rateLine();
        if (!rates.isEmpty()) {
            drawShadowed(c, rates, tx, y + gap * line, line == 0 ? textPaint : subPaint);
            line++;
        }
        if (items[Prefs.HUD_ENCODER] && !note.isEmpty()) {
            drawShadowed(c, note, tx, y + gap * line, line == 0 ? textPaint : subPaint);
            line++;
        }
    }

    /** The state shown after a session existed but is not running right now. */
    private void drawState(Canvas c) {
        float cx = getWidth() / 2f;
        float cy = getHeight() / 2f;
        String head = status.isEmpty()
                ? Lang.t("正在重连…", "Reconnecting…") : status;
        drawShadowed(c, head, cx, cy, centrePaint);
    }

    /**
     * "6.25 Mbps · 6 ms" with whichever of the two halves is enabled.  The
     * bitrate keeps its placeholder dash; latency is simply left out when the
     * statistics have no measurement for it yet.
     */
    private String rateLine() {
        String s = "";
        if (items[Prefs.HUD_BITRATE]) {
            s = stats.mbps > 0
                    ? String.format(Locale.US, "%.2f Mbps", stats.mbps) : "— Mbps";
        }
        if (items[Prefs.HUD_LATENCY] && stats.latencyMs >= 0) {
            if (!s.isEmpty()) {
                s += " · ";
            }
            s += String.format(Locale.US, "%.0f ms", stats.latencyMs);
        }
        return s;
    }

    private void drawShadowed(Canvas c, String s, float x, float base, Paint p) {
        if (s == null || s.isEmpty()) {
            return;
        }
        shadowPaint.setTextSize(p.getTextSize());
        shadowPaint.setTypeface(p.getTypeface());
        float o = dp(1);
        c.drawText(s, x - o, base, shadowPaint);
        c.drawText(s, x + o, base, shadowPaint);
        c.drawText(s, x, base - o, shadowPaint);
        c.drawText(s, x, base + o, shadowPaint);
        if (p == textPaint) {
            // The latency line is tinted, so take its colour from the live value.
            p.setColor(cText);
        }
        c.drawText(s, x, base, p);
    }

    private void drawWaiting(Canvas c) {
        float cx = getWidth() / 2f;
        float cy = getHeight() / 2f;
        String head = status.isEmpty()
                ? Lang.t("正在查找电脑端…", "Looking for the PC…") : status;
        c.drawText(head, cx, cy, centrePaint);
        c.drawText(wireless
                        ? Lang.t("在电脑端切到「无线」并点「开始投屏」，手机就会自动连上",
                                "Switch the PC to Wireless and press Start — "
                                        + "this phone connects by itself")
                        : Lang.t("用数据线连上电脑，然后在电脑端点「开始投屏」",
                                "Connect this phone to the PC with the USB cable, "
                                        + "then press \"Start\" on the PC"),
                cx, cy + sp(26), centreSubPaint);
        c.drawText(Lang.t("拖动右上角的按钮可以移动它，点一下打开设置",
                        "Drag the top-right button to move it; tap it to open the settings"),
                cx, cy + sp(46), centreSubPaint);
    }

    /**
     * A "tune" glyph: three sliders, each with a knob at a different position.
     * A cog drawn from eight radial stubs reads as a ship's wheel at this size;
     * sliders stay legible and cost three lines and three dots.
     *
     * The plate under it is a rounded square, not a circle: the host window's
     * controls are all rounded rectangles with a 1px edge, and a square sits
     * flush in a corner the way a circle refuses to.
     */
    private void drawGear(Canvas c) {
        // Pressed state, so a press that has not moved yet still answers.  The
        // button used to only light up while dragging, which made a normal tap
        // feel like the app had not heard it.
        int ink = dragging ? cGood : cText;
        float half = gearR * (dragging ? 1.06f : 1f);
        float rad = dp(8);
        RectF box = new RectF(gearCx - half, gearCy - half, gearCx + half, gearCy + half);
        c.drawRoundRect(box, rad, rad, dragging ? gearPressBg : gearBgPaint);
        gearEdgePaint.setColor(dragging ? 0x66FFFFFF : 0x33FFFFFF);
        c.drawRoundRect(box, rad, rad, gearEdgePaint);
        gearPaint.setStyle(Paint.Style.STROKE);
        gearPaint.setStrokeWidth(dp(dragging ? 2.6f : 2.1f));
        gearPaint.setColor(ink);
        float span = gearR * 0.52f;
        float[] knobs = {-0.34f, 0.30f, -0.04f};
        dotPaint.setColor(ink);
        for (int i = 0; i < 3; i++) {
            float row = gearCy + gearR * (i - 1) * 0.36f;
            c.drawLine(gearCx - span, row, gearCx + span, row, gearPaint);
            c.drawCircle(gearCx + span * knobs[i], row, dp(2.8f), dotPaint);
        }
    }

    /**
     * Is this touch on the button?
     *
     * The target is deliberately larger than the drawn plate: 28dp was hard to
     * hit with a finger on glass, and this button is the only way back into the
     * settings once the read-out covers something.  34dp across is the smallest
     * that still feels like a button rather than a skilful aim.
     */
    private boolean onGear(MotionEvent e) {
        float dx = Math.abs(e.getX() - gearCx);
        float dy = Math.abs(e.getY() - gearCy);
        float half = Math.max(gearR * 1.25f, dp(17f));
        return dx <= half && dy <= half;
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                // Only the button is ours.  Returning false for everything else
                // is what keeps the desktop underneath fully clickable;
                // FrameLayout then hands this touch to the surface.
                if (!gearShown || !onGear(e)) {
                    return false;
                }
                dragging = true;
                moved = false;
                downX = e.getX();
                downY = e.getY();
                dragDx = e.getX() - gearCx;
                dragDy = e.getY() - gearCy;
                invalidate();
                return true;

            case MotionEvent.ACTION_MOVE:
                if (!dragging) {
                    return false;
                }
                // A drag only starts once the finger has really travelled --
                // but "travelled" is measured from where the finger went down,
                // not from the button's centre.  Measuring from the centre was
                // the bug behind issue #4: the button is 21dp across, so a tap
                // near its rim (which is where people aim) was already further
                // than the threshold from the centre, the very first move event
                // set moved, and the tap came out as a drag -- the settings
                // panel opened only when the finger hit the middle exactly and
                // did not twitch.
                if (!moved
                        && Math.abs(e.getX() - downX) + Math.abs(e.getY() - downY)
                        > dragSlop) {
                    moved = true;
                }
                if (moved) {
                    float m = dp(9) + gearR;
                    float nx = Math.max(m, Math.min(getWidth() - m, e.getX() - dragDx));
                    float ny = Math.max(m, Math.min(getHeight() - m, e.getY() - dragDy));
                    gearCx = nx;
                    gearCy = ny;
                    float spanX = Math.max(1f, getWidth() - 2 * m);
                    float spanY = Math.max(1f, getHeight() - 2 * m);
                    gearFx = clamp01((nx - m) / spanX);
                    gearFy = clamp01((ny - m) / spanY);
                    invalidate();
                }
                return true;

            case MotionEvent.ACTION_UP:
                if (!dragging) {
                    return false;
                }
                dragging = false;
                invalidate();
                if (moved) {
                    if (listener != null) {
                        listener.onGearMoved(gearFx, gearFy);
                    }
                } else if (onGear(e) && listener != null) {
                    listener.onGear();
                }
                return true;

            case MotionEvent.ACTION_CANCEL:
                if (!dragging) {
                    return false;
                }
                dragging = false;
                invalidate();
                return true;

            default:
                return dragging;
        }
    }
}
