package com.droidextend;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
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
 * <p>The shell is drawn in the platform Material Design look: a dark surface,
 * the teal accent, native radio buttons and check boxes.  The "video" is a
 * dark wash, the numbers are sample values, and the controls only paint their
 * own state.  Nothing here talks to the stream, the input link or the
 * preferences.
 */
public final class CastPanelActivity extends Activity {

    private static final int MODE_USB = 0;
    private static final int MODE_WIFI = 1;

    private ShellUi ui;
    private int mode = MODE_USB;
    private LinearLayout panel;
    private LinearLayout box;
    private TextView chip;
    private TextView hudView;
    private TextView hudPreview;
    private CheckBox hudCheck;

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        ui = new ShellUi(this);
        if (getIntent() != null && "wifi".equals(getIntent().getStringExtra("mode"))) {
            mode = MODE_WIFI;
        }
        setContentView(build());
        setMode(mode);
    }

    @Override protected void onResume() {
        super.onResume();
        // The detailed settings page edits the in-memory HUD selection.
        syncHudControls();
    }

    private View build() {
        final FrameLayout root = new FrameLayout(this);
        GradientDrawable wash = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
                new int[]{0xFF16202A, 0xFF0A0D11});
        root.setBackground(wash);

        // Stand-in for the video: a caption in the middle of a dark wash.
        LinearLayout mid = new LinearLayout(this);
        mid.setOrientation(LinearLayout.VERTICAL);
        mid.setGravity(Gravity.CENTER);
        TextView midTitle = ui.text("投屏画面预览", 22f, 0xFFD5DAE2, true);
        midTitle.setGravity(Gravity.CENTER);
        mid.addView(midTitle);
        TextView midNote = ui.text("界面空壳 · 非真实画面", 12.5f, 0xFF8C939F, false);
        midNote.setGravity(Gravity.CENTER);
        midNote.setPadding(0, ui.dp(6), 0, 0);
        mid.addView(midNote);
        // Sits in the upper part of the wash, clear of the panel below it.
        FrameLayout.LayoutParams midLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        midLp.topMargin = ui.dp(150);
        root.addView(mid, midLp);

        // The read-out along the top edge, as the live HUD would show it.
        LinearLayout top = new LinearLayout(this);
        top.setOrientation(LinearLayout.HORIZONTAL);
        top.setGravity(Gravity.CENTER_VERTICAL);
        top.setPadding(ui.dp(22), ui.dp(10), ui.dp(12), 0);
        hudView = ui.text("", 12f, 0xFFB9BFC8, false);
        hudView.setTypeface(Typeface.MONOSPACE);
        top.addView(hudView, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        ImageButton gear = ui.iconButton(R.drawable.ic_settings, ShellUi.TEXT, "投屏设置");
        gear.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                setPanelOpen(panel.getVisibility() != View.VISIBLE);
            }
        });
        top.addView(gear);
        FrameLayout.LayoutParams tl = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP);
        top.setMinimumHeight(ui.dp(48));
        root.addView(top, tl);

        // The Material bottom sheet.
        panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackground(ui.round(ShellUi.SURFACE, 28f, 0));
        panel.setPadding(ui.dp(20), ui.dp(10), ui.dp(14), ui.dp(18));
        panel.setClickable(true);

        View handle = new View(this);
        handle.setBackground(ui.round(0xFF4A4A4A, 2f, 0));
        LinearLayout.LayoutParams hl = new LinearLayout.LayoutParams(ui.dp(36), ui.dp(4));
        hl.gravity = Gravity.CENTER_HORIZONTAL;
        panel.addView(handle, hl);

        LinearLayout head = new LinearLayout(this);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(ui.text("投屏设置", 20f, ShellUi.TEXT, true));

        chip = ui.text("", 12f, ShellUi.ACCENT, true);
        chip.setBackground(ui.round(0x1F80CBC4, 16f, 0));
        chip.setPadding(ui.dp(10), ui.dp(3), ui.dp(10), ui.dp(3));
        LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        cl.leftMargin = ui.dp(12);
        head.addView(chip, cl);

        head.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));

        ImageButton close = ui.iconButton(R.drawable.ic_close, ShellUi.DIM, "关闭");
        close.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                setPanelOpen(false);
            }
        });
        head.addView(close);
        panel.addView(head);

        TextView caption = ui.text("界面空壳 · 演示数据，尚未接入投屏", 11.5f, ShellUi.FAINT, false);
        caption.setPadding(ui.dp(2), ui.dp(2), 0, 0);
        panel.addView(caption);

        // Only here so both flavours of the panel can be reviewed on one phone.
        LinearLayout preview = new LinearLayout(this);
        preview.setOrientation(LinearLayout.HORIZONTAL);
        preview.setGravity(Gravity.CENTER_VERTICAL);
        preview.addView(ui.text("预览模式", 12.5f, ShellUi.DIM, false),
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        LinearLayout radios = ui.radioRow(new String[]{"有线", "无线"}, mode, new ShellUi.Pick() {
            @Override public void onPick(int index) {
                setMode(index);
            }
        });
        LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(ui.dp(220),
                ViewGroup.LayoutParams.WRAP_CONTENT);
        preview.addView(radios, rl);
        LinearLayout.LayoutParams pl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        pl.topMargin = ui.dp(10);
        panel.addView(preview, pl);

        box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        panel.addView(box, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        Button more = ui.primaryButton("更多设置");
        more.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                startActivity(new Intent(CastPanelActivity.this, SettingsActivity.class));
            }
        });
        LinearLayout.LayoutParams ml = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        ml.topMargin = ui.dp(16);
        ml.leftMargin = ui.dp(6);
        ml.rightMargin = ui.dp(6);
        panel.addView(more, ml);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                Math.min(ui.dp(520), getResources().getDisplayMetrics().widthPixels - ui.dp(32)),
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        lp.bottomMargin = ui.dp(16);
        root.addView(panel, lp);
        return root;
    }

    private void setPanelOpen(boolean open) {
        panel.setVisibility(open ? View.VISIBLE : View.GONE);
    }

    private void setMode(int m) {
        mode = m;
        chip.setText(m == MODE_USB ? "有线 · USB" : "无线 · Wi‑Fi");
        box.removeAllViews();
        if (m == MODE_USB) {
            fillUsb(box);
        } else {
            fillWifi(box);
        }
        syncHudControls();
    }

    /**
     * The read-out block shared by both links: the native "show HUD" check box,
     * a live preview of the selected read-outs and the shortcut into the
     * detailed settings page where the items are picked.
     */
    private void addHudBlock(LinearLayout box) {
        // A sub-heading of "画面": dimmer than the section titles above it.
        TextView sub = ui.text("状态浮窗", 12.5f, ShellUi.DIM, true);
        sub.setPadding(0, ui.dp(12), 0, ui.dp(4));
        box.addView(sub);

        hudCheck = ui.checkRow("显示状态浮窗", ShellState.hudOn);
        hudCheck.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                ShellState.hudOn = hudCheck.isChecked();
                syncHudControls();
            }
        });
        box.addView(hudCheck);

        hudPreview = ui.text("", 12f, ShellUi.HUD_FG, false);
        hudPreview.setTypeface(Typeface.MONOSPACE);
        hudPreview.setBackground(ui.round(ShellUi.HUD_BG, 10f, 0));
        hudPreview.setPadding(ui.dp(12), ui.dp(10), ui.dp(12), ui.dp(10));
        hudPreview.setLineSpacing(0, 1.2f);
        LinearLayout.LayoutParams hl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        hl.topMargin = ui.dp(2);
        box.addView(hudPreview, hl);

        Button custom = ui.textButton("自定义显示内容 ›");
        custom.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                startActivity(new Intent(CastPanelActivity.this, SettingsActivity.class));
            }
        });
        LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        cl.gravity = Gravity.END;
        cl.topMargin = ui.dp(2);
        box.addView(custom, cl);
    }

    /** Paints the HUD read-out and preview after the selection changed anywhere. */
    private void syncHudControls() {
        if (hudView == null || hudPreview == null || hudCheck == null) {
            return;
        }
        String text = ShellState.hudText();
        hudView.setText(text);
        hudCheck.setChecked(ShellState.hudOn);
        boolean empty = text.isEmpty();
        hudPreview.setText(empty
                ? (ShellState.hudOn ? "未选择要显示的项目" : "状态浮窗已关闭")
                : text);
        hudPreview.setTextColor(empty ? ShellUi.FAINT : ShellUi.HUD_FG);
    }

    /** USB: the link is a cable, so the panel talks about the cable and the picture. */
    private void fillUsb(LinearLayout box) {
        LinearLayout status = statusCard("USB · d1de99c4", "Xiaomi 24091RPADC · 电脑端正在投屏");
        add(box, status, 2);

        box.addView(ui.segTitle("画面"));
        addHudBlock(box);
        add(box, ui.checkRow("让画面铺满屏幕（裁掉多余边缘）", false), 0);

        box.addView(ui.segTitle("屏幕方向"));
        LinearLayout dir = ui.radioRow(new String[]{"跟随系统", "一直横屏", "一直竖屏"}, 0, pickStub());
        add(box, dir, 2);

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
        add(box, btns, 4);
        add(box, ui.checkRow("断线后自动重连", true), 0);

        box.addView(ui.segTitle("画面"));
        addHudBlock(box);
        add(box, ui.checkRow("让画面铺满屏幕（裁掉多余边缘）", false), 0);

        box.addView(ui.segTitle("屏幕方向"));
        LinearLayout dir = ui.radioRow(new String[]{"跟随系统", "一直横屏", "一直竖屏"}, 0, pickStub());
        add(box, dir, 2);
    }

    private LinearLayout statusCard(String link, String sub) {
        LinearLayout status = new LinearLayout(this);
        status.setOrientation(LinearLayout.VERTICAL);
        status.setBackground(ui.round(ShellUi.SURFACE_HI, 14f, 0));
        status.setPadding(ui.dp(12), ui.dp(10), ui.dp(12), ui.dp(10));

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.addView(ui.dot(ShellUi.ACCENT), new LinearLayout.LayoutParams(ui.dp(8), ui.dp(8)));
        TextView state = ui.text("已连接（演示）", 13.5f, ShellUi.TEXT, true);
        LinearLayout.LayoutParams stl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        stl.leftMargin = ui.dp(8);
        row.addView(state, stl);
        row.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));
        TextView l = ui.text(link, 12f, ShellUi.DIM, false);
        l.setTypeface(Typeface.MONOSPACE);
        row.addView(l);
        status.addView(row);

        TextView s = ui.text(sub, 12f, ShellUi.DIM, false);
        s.setPadding(0, ui.dp(6), 0, 0);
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
