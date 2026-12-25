package com.droidextend;

import android.app.Activity;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.AccelerateInterpolator;
import android.view.animation.DecelerateInterpolator;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * The settings panel that opens while casting — interface shell only.
 *
 * <p>Everything a user touches mid-cast lives here, and the panel is shaped
 * by how the phone is connected: USB gets the cable-specific facts, Wi-Fi
 * gets the wireless link controls.  Everything that is not about the current
 * cast sits one step deeper, behind "更多设置" (SettingsActivity).
 *
 * <p>The shell follows the real cast screen's look rather than a Material
 * sheet: a neutral dark wash for the (placeholder) video, the formal HUD
 * read-out in the top-left corner with no caption words, the round translucent
 * tune button in the top-right, and a compact charcoal settings popover in the
 * bottom-right corner.  Native check boxes and radio buttons are kept, tinted
 * onto the same charcoal / green accents as the host window.  The numbers are
 * sample values and the controls only paint their own state; nothing here
 * talks to the stream, the input link or the preferences.
 */
public final class CastPanelActivity extends Activity {

    private static final int MODE_USB = 0;
    private static final int MODE_WIFI = 1;
    private static final int PANEL_MAX_DP = 392;

    private ShellUi ui;
    private int mode = MODE_USB;
    private LinearLayout panel;
    private LinearLayout box;
    private TextView chip;
    private TextView hudTop;
    private TextView hudPreview;
    private CheckBox hudCheck;
    /** The user's intent, tracked separately from the view so a closing
     *  animation can never hide a panel that was re-opened while it ran. */
    private boolean panelOpen = true;

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        ui = new ShellUi(this);
        if (getIntent() != null && "wifi".equals(getIntent().getStringExtra("mode"))) {
            mode = MODE_WIFI;
        }
        hideSystemUi();
        View root = build();
        setContentView(root);
        setMode(mode, false);
        if (saved == null) {
            // Opening the sheet: the whole surface settles in with a short fade
            // and a few dp of upward travel.  ViewPropertyAnimator follows the
            // system animator scale, so "remove animations" skips it for free.
            root.setAlpha(0f);
            root.setTranslationY(ui.dp(10));
            root.animate().alpha(1f).translationY(0f).setDuration(190)
                    .setInterpolator(new DecelerateInterpolator()).start();
        }
    }

    @Override protected void onResume() {
        super.onResume();
        // The detailed settings page edits the in-memory HUD selection.
        syncHudControls(false);
    }

    @Override public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        // Coming back from the settings page or a system dialog: the bars may
        // have been restored, so hide them again.
        if (hasFocus) {
            hideSystemUi();
        }
    }

    @Override public void onConfigurationChanged(Configuration cfg) {
        super.onConfigurationChanged(cfg);
        hideSystemUi();
    }

    /**
     * Edge-to-edge, exactly like the real cast screen (MainActivity): the
     * window is laid out under the status and navigation bars and both are
     * hidden; immersive-sticky keeps them hidden until a deliberate swipe.
     */
    private void hideSystemUi() {
        getWindow().getDecorView().setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
    }

    private View build() {
        final FrameLayout root = new FrameLayout(this);
        // Stand-in for the video: a neutral dark wash with its caption.  It
        // fills the whole window so no system-bar or cutout edge can show.
        GradientDrawable wash = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
                new int[]{0xFF14161B, 0xFF0A0B0D});
        root.setBackground(wash);

        LinearLayout mid = new LinearLayout(this);
        mid.setOrientation(LinearLayout.VERTICAL);
        mid.setGravity(Gravity.CENTER);
        TextView midTitle = ui.text("投屏画面预览", 19f, 0xFFC9CDD5, true);
        midTitle.setGravity(Gravity.CENTER);
        mid.addView(midTitle);
        TextView midNote = ui.text("界面空壳 · 非真实画面", 12f, ShellUi.FAINT, false);
        midNote.setGravity(Gravity.CENTER);
        midNote.setPadding(0, ui.dp(4), 0, 0);
        mid.addView(midNote);
        // Sits in the upper part of the wash, clear of the panel below it.
        FrameLayout.LayoutParams midLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        midLp.topMargin = ui.dp(150);
        root.addView(mid, midLp);

        // The read-out along the top edge, as the live HUD shows it: dot and
        // three unlabelled rows, light on dark.  No "采集 / 发送" captions.
        LinearLayout top = new LinearLayout(this);
        top.setOrientation(LinearLayout.HORIZONTAL);
        top.setGravity(Gravity.TOP);
        top.setPadding(ui.dp(22), ui.dp(10), ui.dp(10), 0);
        hudTop = ui.text("", 12.5f, ShellUi.HUD_FG, false);
        top.addView(hudTop, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        ImageButton gear = ui.circleIconButton(R.drawable.ic_settings, ShellUi.TEXT,
                "投屏设置", 44, 0x990E0F12, 0x3DFFFFFF);
        gear.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                setPanelOpen(!panelOpen);
            }
        });
        top.addView(gear);
        FrameLayout.LayoutParams tl = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP);
        root.addView(top, tl);

        // The compact settings popover, anchored in the bottom-right corner
        // under the tune button: small radius, hairline edge, tight rows.
        panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackground(ui.round(ShellUi.SURFACE, 14f, ShellUi.LINE2));
        panel.setClipToOutline(true);
        panel.setPadding(ui.dp(14), ui.dp(6), ui.dp(14), ui.dp(12));
        panel.setClickable(true);

        LinearLayout head = new LinearLayout(this);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(ui.text("投屏设置", 15f, ShellUi.TEXT, true));

        chip = ui.text("", 11f, ShellUi.ACCENT, true);
        chip.setBackground(ui.round(0x1F3FD1A5, 9f, 0));
        chip.setPadding(ui.dp(8), ui.dp(2), ui.dp(8), ui.dp(3));
        LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        cl.leftMargin = ui.dp(8);
        head.addView(chip, cl);

        head.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));

        ImageButton close = ui.iconButton(R.drawable.ic_close, ShellUi.DIM, "关闭", 40);
        close.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                setPanelOpen(false);
            }
        });
        head.addView(close);
        panel.addView(head);

        TextView caption = ui.text("界面空壳 · 演示数据，尚未接入投屏", 11f, ShellUi.FAINT, false);
        caption.setPadding(ui.dp(1), 0, 0, ui.dp(2));
        panel.addView(caption);

        // Only here so both flavours of the panel can be reviewed on one phone.
        LinearLayout preview = new LinearLayout(this);
        preview.setOrientation(LinearLayout.HORIZONTAL);
        preview.setGravity(Gravity.CENTER_VERTICAL);
        preview.addView(ui.text("预览模式", 12.5f, ShellUi.DIM, false),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        LinearLayout radios = ui.radioRow(new String[]{"有线", "无线"}, mode, new ShellUi.Pick() {
            @Override public void onPick(int index) {
                setMode(index, true);
            }
        });
        preview.addView(radios, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout.LayoutParams pl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        pl.topMargin = ui.dp(2);
        panel.addView(preview, pl);

        box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams bxl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        bxl.topMargin = ui.dp(2);
        panel.addView(box, bxl);

        Button more = ui.primaryButton("更多设置");
        more.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                startActivity(new Intent(CastPanelActivity.this, SettingsActivity.class));
            }
        });
        LinearLayout.LayoutParams ml = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        ml.topMargin = ui.dp(10);
        panel.addView(more, ml);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                Math.min(ui.dp(PANEL_MAX_DP), getResources().getDisplayMetrics().widthPixels - ui.dp(32)),
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.END);
        lp.rightMargin = ui.dp(16);
        lp.bottomMargin = ui.dp(16);
        root.addView(panel, lp);
        return root;
    }

    /**
     * Opens or closes the sheet.  Opening starts from GONE and slides/fades in;
     * closing keeps the view around for the short exit animation and only then
     * sets it GONE (the state callers and accessibility services see).  Both
     * directions run well under 200 ms and never block the next tap.
     */
    private void setPanelOpen(boolean open) {
        if (panel == null) {
            return;
        }
        panelOpen = open;
        panel.animate().cancel();
        if (open) {
            panel.setVisibility(View.VISIBLE);
            panel.setAlpha(0f);
            panel.setTranslationY(ui.dp(14));
            panel.animate().alpha(1f).translationY(0f).setDuration(190)
                    .setInterpolator(new DecelerateInterpolator()).start();
        } else {
            panel.animate().alpha(0f).translationY(ui.dp(10)).setDuration(150)
                    .setInterpolator(new AccelerateInterpolator())
                    .withEndAction(new Runnable() {
                        @Override public void run() {
                            if (!panelOpen) {
                                panel.setVisibility(View.GONE);
                            }
                            panel.setAlpha(1f);
                            panel.setTranslationY(0f);
                        }
                    }).start();
        }
    }

    private void setMode(int m, boolean animate) {
        mode = m;
        chip.setText(m == MODE_USB ? "有线 · USB" : "无线 · Wi‑Fi");
        box.animate().cancel();
        box.removeAllViews();
        if (m == MODE_USB) {
            fillUsb(box);
        } else {
            fillWifi(box);
        }
        syncHudControls(false);
        if (animate) {
            // The panel content changes shape between links; let it settle in
            // with a quick fade instead of snapping.
            box.setAlpha(0f);
            box.setTranslationY(ui.dp(6));
            box.animate().alpha(1f).translationY(0f).setDuration(160)
                    .setInterpolator(new DecelerateInterpolator()).start();
        } else {
            box.setAlpha(1f);
            box.setTranslationY(0f);
        }
    }

    /**
     * The read-out block shared by both links: the native "show HUD" check box,
     * a live preview of the selected read-outs and the shortcut into the
     * detailed settings page where the items are picked.
     */
    private void addHudBlock(LinearLayout box) {
        hudCheck = ui.checkRow("显示状态浮窗", ShellState.hudOn);
        hudCheck.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                boolean on = hudCheck.isChecked();
                ShellState.hudOn = on;
                // Switching it back on fades the read-out in softly; switching
                // it off swaps to the placeholder at once (no flicker).
                syncHudControls(on);
            }
        });
        add(box, hudCheck, 0);

        hudPreview = ui.text("", 12f, ShellUi.HUD_DIM, false);
        hudPreview.setBackground(ui.hudWindow());
        hudPreview.setPadding(ui.dp(12), ui.dp(8), ui.dp(12), ui.dp(8));
        hudPreview.setGravity(Gravity.CENTER_VERTICAL);
        hudPreview.setMinHeight(ui.dp(58));
        add(box, hudPreview, 0);

        Button custom = ui.textButton("自定义显示内容 ›");
        custom.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                startActivity(new Intent(CastPanelActivity.this, SettingsActivity.class));
            }
        });
        LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        cl.gravity = Gravity.END;
        box.addView(custom, cl);
    }

    /** Paints the HUD read-out and preview after the selection changed anywhere. */
    private void syncHudControls() {
        syncHudControls(false);
    }

    /**
     * @param fadeIn gently fades a read-out that just appeared (HUD switched
     *               back on); plain item edits update the text in place so the
     *               preview never blinks.
     */
    private void syncHudControls(boolean fadeIn) {
        if (hudTop == null || hudPreview == null || hudCheck == null) {
            return;
        }
        String[] lines = ShellState.hudLines();
        ui.hudReadout(hudTop, lines, 12.5f, 11f);
        hudCheck.setChecked(ShellState.hudOn);
        hudPreview.animate().cancel();
        if (lines.length == 0) {
            ui.hudPlaceholder(hudPreview,
                    ShellState.hudOn ? "未选择要显示的项目" : "状态浮窗已关闭", 12f);
            hudPreview.setAlpha(1f);
            return;
        }
        ui.hudReadout(hudPreview, lines, 12.5f, 11f);
        if (fadeIn) {
            hudPreview.setAlpha(0.45f);
            hudPreview.animate().alpha(1f).setDuration(150)
                    .setInterpolator(new DecelerateInterpolator()).start();
        } else {
            hudPreview.setAlpha(1f);
        }
    }

    /** USB: the link is a cable, so the panel talks about the cable and the picture. */
    private void fillUsb(LinearLayout box) {
        LinearLayout status = statusCard("USB · d1de99c4", "Xiaomi 24091RPADC · 电脑端正在投屏");
        add(box, status, 2);

        box.addView(ui.segTitle("画面"));
        addHudBlock(box);
        add(box, ui.checkRow("让画面铺满屏幕（裁掉多余边缘）", false), 0);

        box.addView(directionRow());

        box.addView(ui.segTitle("USB 直连"));
        add(box, ui.hint("走数据线，不需要打开无线调试。拔掉数据线后投屏会结束。"), 0);
    }

    /** Wi-Fi: the link can drop and the computer can change, so those controls come first. */
    private void fillWifi(LinearLayout box) {
        LinearLayout status = statusCard("Wi‑Fi · 192.168.1.10:27183",
                "Xiaomi 24091RPADC · 延迟 — ms · 码率 — Mbps");
        add(box, status, 2);

        box.addView(ui.segTitle("无线连接"));
        LinearLayout btns = new LinearLayout(this);
        btns.setOrientation(LinearLayout.HORIZONTAL);
        Button pair = ui.button("重新配对");
        pair.setOnClickListener(stub("重新配对"));
        Button drop = ui.button("断开连接");
        drop.setOnClickListener(stub("断开连接"));
        LinearLayout.LayoutParams bl = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        bl.rightMargin = ui.dp(8);
        btns.addView(pair, bl);
        btns.addView(drop, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        add(box, btns, 0);
        add(box, ui.checkRow("断线后自动重连", true), 0);

        box.addView(ui.segTitle("画面"));
        addHudBlock(box);
        add(box, ui.checkRow("让画面铺满屏幕（裁掉多余边缘）", false), 0);

        box.addView(directionRow());
    }

    /** "屏幕方向" and its three radio choices on one tight line. */
    private View directionRow() {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(ui.dp(40));
        TextView label = ui.text("屏幕方向", 11.5f, ShellUi.DIM, true);
        row.addView(label, new LinearLayout.LayoutParams(ui.dp(68), ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout dir = ui.radioRow(new String[]{"跟随系统", "一直横屏", "一直竖屏"}, 0, pickStub());
        row.addView(dir, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return row;
    }

    private LinearLayout statusCard(String link, String sub) {
        LinearLayout status = new LinearLayout(this);
        status.setOrientation(LinearLayout.VERTICAL);
        status.setBackground(ui.round(ShellUi.FIELD, 8f, ShellUi.LINE));
        status.setPadding(ui.dp(11), ui.dp(7), ui.dp(11), ui.dp(7));

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        View dot = ui.dot(ShellUi.ACCENT);
        row.addView(dot, new LinearLayout.LayoutParams(ui.dp(7), ui.dp(7)));
        TextView state = ui.text("已连接（演示）", 13f, ShellUi.TEXT, true);
        LinearLayout.LayoutParams stl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        stl.leftMargin = ui.dp(7);
        row.addView(state, stl);
        row.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));
        TextView l = ui.text(link, 11.5f, ShellUi.DIM, false);
        l.setTypeface(Typeface.MONOSPACE);
        row.addView(l);
        status.addView(row);

        TextView s = ui.text(sub, 11.5f, ShellUi.DIM, false);
        s.setPadding(0, ui.dp(3), 0, 0);
        status.addView(s);
        return status;
    }

    private void add(LinearLayout parent, View v, float bottomDp) {
        LinearLayout.LayoutParams lp;
        if (v.getLayoutParams() instanceof LinearLayout.LayoutParams) {
            lp = (LinearLayout.LayoutParams) v.getLayoutParams();
        } else {
            lp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        }
        lp.width = ViewGroup.LayoutParams.MATCH_PARENT;
        lp.bottomMargin = ui.dp(bottomDp);
        parent.addView(v, lp);
    }

    private View.OnClickListener stub(final String topic) {
        return new View.OnClickListener() {
            @Override public void onClick(View v) {
                ui.toast("界面空壳：" + topic + "尚未接入");
            }
        };
    }

    private ShellUi.Pick pickStub() {
        return new ShellUi.Pick() {
            @Override public void onPick(int index) {
                ui.toast("界面空壳：选项尚未接入");
            }
        };
    }
}
