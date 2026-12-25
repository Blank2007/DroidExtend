package com.droidextend;

import android.app.Activity;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.DecelerateInterpolator;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/**
 * Detailed phone settings — interface shell only.
 *
 * <p>This screen exists so the layout can be reviewed on a real device: every
 * control paints its own state and nothing else.  No preference is written, no
 * service is called, and the casting sheet does not know about it yet.  Wiring
 * it up is a later stage.
 *
 * <p>The page is shaped like the host's settings view (rust/dx-shell/web
 * app.js renderPicture / renderDevice and style.css): one centred reading
 * column of quiet charcoal cards, small secondary-grey section titles, rows on
 * a two-column grid (muted label column, light value / control column), right
 * aligned values with a chevron for rows that open something, inline radio
 * groups and outline buttons with a single light primary button.  Native
 * check boxes and radio buttons are kept.
 *
 * <p>The one interactive piece is the HUD block: its check boxes edit the
 * in-memory selection in {@link ShellState}, which the casting panel previews.
 */
public final class SettingsActivity extends Activity {

    /** Max width of the centred settings column, in dp (a narrow host page). */
    private static final int COLUMN_DP = 640;

    private ShellUi ui;
    private View root;
    private TextView hudPreview;
    private CheckBox hudMaster;
    private final CheckBox[] hudItems = new CheckBox[ShellState.HUD_ITEMS];

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        AppLog.init(this);
        ui = new ShellUi(this);
        hideSystemUi();
        root = build();
        setContentView(root);
        refreshHudEditor(false);
        if (saved == null) {
            // The page settles in with a short fade and a few dp of travel.
            root.setAlpha(0f);
            root.setTranslationY(ui.dp(10));
            root.animate().alpha(1f).translationY(0f).setDuration(190)
                    .setInterpolator(new DecelerateInterpolator()).start();
        }
    }

    @Override protected void onResume() {
        super.onResume();
        refreshHudEditor(false);
    }

    @Override public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            hideSystemUi();
        }
    }

    @Override public void onConfigurationChanged(Configuration cfg) {
        super.onConfigurationChanged(cfg);
        hideSystemUi();
    }

    /**
     * Edge-to-edge with no status or navigation bar, same flags as the real
     * cast screen (MainActivity.hideSystemUi).  The root is the window's whole
     * background colour, so no black band can show above or below the page.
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
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(ShellUi.BG);
        root.addView(buildHeader());

        ScrollView sv = new ScrollView(this);
        sv.setFillViewport(true);
        sv.setVerticalScrollBarEnabled(false);

        LinearLayout host = new LinearLayout(this);
        host.setOrientation(LinearLayout.VERTICAL);
        host.setGravity(Gravity.CENTER_HORIZONTAL);

        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(ui.dp(6), ui.dp(0), ui.dp(6), ui.dp(30));
        fillBody(body);

        // On a wide screen (landscape tablet) the reading column stays a
        // narrow centred page, like the host's settings pages; in portrait it
        // is the same column with the leftover width left empty at the sides.
        int w = getResources().getDisplayMetrics().widthPixels;
        int col = Math.min(w - ui.dp(32), ui.dp(COLUMN_DP));
        host.addView(body, new LinearLayout.LayoutParams(col, ViewGroup.LayoutParams.WRAP_CONTENT));
        sv.addView(host, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        root.addView(sv, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        return root;
    }

    /**
     * The page header, in the host's settings-head arrangement: back control
     * on the left, a small semibold title, and the light primary "done" action
     * on the right.
     */
    private View buildHeader() {
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(ui.dp(12), ui.dp(10), ui.dp(20), ui.dp(6));

        ImageButton back = ui.iconButton(R.drawable.ic_arrow_back, ShellUi.TEXT, "返回", 40);
        back.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                finish();
            }
        });
        bar.addView(back);

        TextView title = ui.text("详细设置", 15f, ShellUi.TEXT, true);
        LinearLayout.LayoutParams tl = new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        tl.leftMargin = ui.dp(4);
        bar.addView(title, tl);

        TextView tag = ui.text("界面空壳", 11f, ShellUi.FAINT, false);
        tag.setBackground(ui.round(ShellUi.FIELD, 11f, ShellUi.LINE));
        tag.setPadding(ui.dp(10), ui.dp(4), ui.dp(10), ui.dp(4));
        bar.addView(tag);

        Button done = ui.primaryButton("完成");
        done.setPadding(ui.dp(16), ui.dp(7), ui.dp(16), ui.dp(7));
        LinearLayout.LayoutParams dl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        dl.leftMargin = ui.dp(10);
        done.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                finish();
            }
        });
        bar.addView(done, dl);
        return bar;
    }

    private void fillBody(LinearLayout body) {
        TextView note = ui.text("界面空壳预览 · 以下控件仅展示布局，尚未接入功能。",
                11.5f, ShellUi.FAINT, false);
        note.setPadding(ui.dp(5), ui.dp(2), 0, 0);
        body.addView(note);

        buildGeneral(body);
        buildPicture(body);
        buildHud(body);
        buildTouch(body);
        buildWireless(body);
        buildLog(body);
        buildAbout(body);

        TextView footer = ui.text("DroidExtend · 手机端详细设置（界面空壳）", 11.5f, ShellUi.FAINT, false);
        footer.setGravity(Gravity.CENTER);
        footer.setPadding(0, ui.dp(22), 0, 0);
        body.addView(footer);
    }

    // ------------------------------------------------------------------ groups

    private void buildGeneral(LinearLayout body) {
        LinearLayout g = group(body, "通用");
        row(g, ui.valueRow("语言", "简体中文", stub("语言切换")), true);
        row(g, ui.checkRow("界面动画", true, ShellUi.ROW_PAD_DP), true);
        row(g, ui.checkRow("断开连接后 5 秒自动退出", true, ShellUi.ROW_PAD_DP), false);
    }

    private void buildPicture(LinearLayout body) {
        LinearLayout g = group(body, "画面");
        row(g, ui.checkRow("让画面铺满屏幕（裁掉多余边缘）", false, ShellUi.ROW_PAD_DP), true);
        // Label column + control column, exactly like the host's "模式" row.
        row(g, ui.labeledRow("屏幕方向",
                ui.radioRow(new String[]{"跟随系统", "一直横屏", "一直竖屏"}, 0, pickStub())), false);
    }

    /**
     * The HUD editor: which read-outs the floating status strip may show.  The
     * selection feeds the live preview right here and the small strip on the
     * casting panel; both are in-memory shell state for now.
     */
    private void buildHud(LinearLayout body) {
        LinearLayout g = group(body, "状态浮窗");

        hudPreview = ui.text("", 12f, ShellUi.HUD_DIM, false);
        hudPreview.setBackground(ui.hudWindow());
        hudPreview.setPadding(ui.dp(12), ui.dp(10), ui.dp(12), ui.dp(10));
        hudPreview.setGravity(Gravity.CENTER_VERTICAL);
        hudPreview.setMinHeight(ui.dp(62));
        g.addView(hudPreview, inset(ShellUi.ROW_PAD_DP, 10, ShellUi.ROW_PAD_DP, 4));

        TextView explain = ui.hint("显示在投屏画面上的实时读数。勾选想保留的项目，小窗会实时预览。");
        explain.setPadding(ui.dp(ShellUi.ROW_PAD_DP), ui.dp(4), ui.dp(ShellUi.ROW_PAD_DP), ui.dp(6));
        g.addView(explain, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        hudMaster = ui.checkRow("显示状态浮窗", ShellState.hudOn, ShellUi.ROW_PAD_DP);
        hudMaster.setOnClickListener(hudEditor);
        row(g, hudMaster, true);

        TextView sub = ui.text("在浮窗里显示", 12f, ShellUi.DIM, false);
        sub.setPadding(ui.dp(ShellUi.ROW_PAD_DP), ui.dp(8), ui.dp(ShellUi.ROW_PAD_DP), ui.dp(2));
        g.addView(sub, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        for (int i = 0; i < ShellState.HUD_ITEMS; i++) {
            CheckBox cb = ui.checkRow(ShellState.HUD_NAMES[i], ShellState.hudItems[i], ShellUi.ROW_PAD_DP);
            cb.setOnClickListener(hudEditor);
            hudItems[i] = cb;
            row(g, cb, i < ShellState.HUD_ITEMS - 1);
        }

        TextView foot = ui.footnote("视图为界面空壳；读数为示例数值，不来自投屏。");
        foot.setPadding(ui.dp(ShellUi.ROW_PAD_DP), ui.dp(6), ui.dp(ShellUi.ROW_PAD_DP), ui.dp(10));
        g.addView(foot, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
    }

    private final View.OnClickListener hudEditor = new View.OnClickListener() {
        @Override public void onClick(View v) {
            boolean wasOn = ShellState.hudOn;
            ShellState.hudOn = hudMaster.isChecked();
            for (int i = 0; i < ShellState.HUD_ITEMS; i++) {
                ShellState.hudItems[i] = hudItems[i].isChecked();
            }
            // Turning the HUD back on fades the read-out in; editing items
            // while it is on only swaps the text in place (no blinking).
            refreshHudEditor(!wasOn && ShellState.hudOn);
        }
    };

    /**
     * Paints the preview and enables the per-item rows only while the HUD is
     * on.  The callbacks on the native views are the single source of truth.
     */
    private void refreshHudEditor(boolean fadeIn) {
        if (hudPreview == null) {
            return;
        }
        String[] lines = ShellState.hudLines();
        hudPreview.animate().cancel();
        if (lines.length == 0) {
            ui.hudPlaceholder(hudPreview,
                    ShellState.hudOn ? "未选择要显示的项目" : "状态浮窗已关闭", 12f);
            hudPreview.setAlpha(1f);
        } else {
            ui.hudReadout(hudPreview, lines, 12.5f, 11f);
            if (fadeIn) {
                hudPreview.setAlpha(0.45f);
                hudPreview.animate().alpha(1f).setDuration(150)
                        .setInterpolator(new DecelerateInterpolator()).start();
            } else {
                hudPreview.setAlpha(1f);
            }
        }
        if (hudMaster != null) {
            hudMaster.setChecked(ShellState.hudOn);
        }
        boolean on = ShellState.hudOn;
        for (int i = 0; i < ShellState.HUD_ITEMS; i++) {
            if (hudItems[i] == null) {
                continue;
            }
            hudItems[i].setChecked(ShellState.hudItems[i]);
            hudItems[i].setEnabled(on);
            hudItems[i].setAlpha(on ? 1f : 0.38f);
        }
    }

    private void buildTouch(LinearLayout body) {
        LinearLayout g = group(body, "触摸");
        TextView help = ui.hint(
                "单指点击　单击左键\n"
                + "单指连点两下　双击左键\n"
                + "单指拖动　按住左键拖动（选中、移动窗口、拉选框）\n"
                + "单指长按半秒　单击右键\n"
                + "双指上下滑动　滚轮\n"
                + "双指快速轻点　单击右键");
        help.setPadding(ui.dp(ShellUi.ROW_PAD_DP), ui.dp(10), ui.dp(ShellUi.ROW_PAD_DP), ui.dp(4));
        g.addView(help, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        g.addView(ui.subTitle("触摸认证（可选）"));
        TextView explain = ui.hint("填入与电脑端相同的 64 位十六进制密钥后，触摸输入会要求先通过认证。");
        explain.setPadding(ui.dp(ShellUi.ROW_PAD_DP), ui.dp(1), ui.dp(ShellUi.ROW_PAD_DP), ui.dp(6));
        g.addView(explain, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        EditText secret = ui.input("64 位十六进制密钥",
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        secret.setTypeface(Typeface.MONOSPACE);
        g.addView(secret, inset(ShellUi.ROW_PAD_DP, 2, ShellUi.ROW_PAD_DP, 8));

        Button save = ui.button("保存密钥");
        save.setOnClickListener(stub("保存密钥"));
        g.addView(save, buttonLp(ShellUi.ROW_PAD_DP, 0, ShellUi.ROW_PAD_DP, 10));
    }

    private void buildWireless(LinearLayout body) {
        LinearLayout g = group(body, "无线连接");
        LanClient lan = LanClient.get(this);
        String model = Build.MODEL == null ? "" : Build.MODEL.trim();
        if (model.isEmpty()) model = "Android";
        row(g, ui.valueRow("本机名称", model, null), true);

        String code = lan.pairingActive() ? lan.pairingCode() : "";
        String codeText = code == null ? "" : code.trim();
        if (codeText.length() == 6) codeText = codeText.substring(0, 3) + " " + codeText.substring(3);
        row(g, ui.valueRow("配对码", codeText.isEmpty() ? "未开始" : codeText, null), false);

        TextView pairing = ui.hint("在「无线连接」页点「配对新电脑」生成 6 位配对码，然后在电脑端首页的「无线」设备列表里输入；120 秒内有效。");
        pairing.setPadding(ui.dp(ShellUi.ROW_PAD_DP), ui.dp(2), ui.dp(ShellUi.ROW_PAD_DP), ui.dp(4));
        g.addView(pairing, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        java.util.List<LanClient.Paired> paired = lan.paired();
        String pairedText = "未配对";
        if (paired != null && !paired.isEmpty()) {
            LanClient.Paired first = paired.get(0);
            pairedText = paired.size() == 1 ? first.pcName : first.pcName + " 等 " + paired.size() + " 台";
        }
        row(g, ui.valueRow("已配对电脑", pairedText, null), false);
        Button page = ui.button("打开无线连接页（配对 / 连接 / 手动添加地址）");
        page.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                startActivity(new Intent(SettingsActivity.this, WirelessActivity.class));
            }
        });
        g.addView(page, buttonLp(ShellUi.ROW_PAD_DP, 9, ShellUi.ROW_PAD_DP, 8));
    }

    private void buildLog(LinearLayout body) {
        LinearLayout g = group(body, "后台与日志");
        g.addView(ui.subTitle("保持连接"));

        LinearLayout btns = new LinearLayout(this);
        btns.setOrientation(LinearLayout.HORIZONTAL);
        Button start = ui.button("自启动白名单");
        start.setOnClickListener(stub("自启动白名单"));
        Button power = ui.button("省电设置");
        power.setOnClickListener(stub("省电设置"));
        LinearLayout.LayoutParams bl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        bl.rightMargin = ui.dp(8);
        btns.addView(start, bl);
        btns.addView(power, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout.LayoutParams btl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        btl.leftMargin = ui.dp(ShellUi.ROW_PAD_DP);
        btl.topMargin = ui.dp(3);
        btl.bottomMargin = ui.dp(8);
        g.addView(btns, btl);

        row(g, ui.checkRow("把日志写到文件", false, ShellUi.ROW_PAD_DP), true);

        String path = AppLog.path();
        TextView file = ui.footnote("日志文件：" + (path.isEmpty() ? "DroidExtend.log" : path));
        file.setPadding(ui.dp(ShellUi.ROW_PAD_DP), ui.dp(8), ui.dp(ShellUi.ROW_PAD_DP), ui.dp(6));
        g.addView(file, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        Button clear = ui.button("清空日志");
        clear.setOnClickListener(stub("清空日志"));
        g.addView(clear, buttonLp(ShellUi.ROW_PAD_DP, 0, ShellUi.ROW_PAD_DP, 10));
    }

    private void buildAbout(LinearLayout body) {
        LinearLayout g = group(body, "关于");
        row(g, ui.valueRow("版本", "v" + versionName(), null), true);

        Button update = ui.button("检查更新");
        update.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                startActivity(new Intent(SettingsActivity.this, UpdateActivity.class));
            }
        });
        g.addView(update, buttonLp(ShellUi.ROW_PAD_DP, 9, ShellUi.ROW_PAD_DP, 8));

        row(g, ui.valueRow("开源许可与致谢", "查看", stub("开源许可")), false);
    }

    // ------------------------------------------------------------------ helpers

    /**
     * One settings group: a small secondary-grey title above a charcoal card
     * with a hairline border.  The spacing follows the host's .sec / .st rules
     * (room above the title, a little less below it).
     */
    private LinearLayout group(LinearLayout body, String title) {
        TextView t = ui.text(title, 12f, ShellUi.DIM, true);
        t.setPadding(ui.dp(5), ui.dp(18), 0, ui.dp(7));
        body.addView(t);
        LinearLayout c = ui.card();
        c.setPadding(0, ui.dp(4), 0, ui.dp(4));
        body.addView(c, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return c;
    }

    /** Adds one full-width row to a card, optionally followed by a hairline. */
    private void row(LinearLayout card, View v, boolean dividerAfter) {
        card.addView(v, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        if (dividerAfter) {
            View d = ui.divider();
            LinearLayout.LayoutParams dl = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, ui.dp(1)));
            dl.leftMargin = ui.dp(ShellUi.ROW_PAD_DP);
            dl.rightMargin = ui.dp(ShellUi.ROW_PAD_DP);
            card.addView(d, dl);
        }
    }

    /** Layout params for a full-width child inset on both sides (fields, preview). */
    private LinearLayout.LayoutParams inset(int l, int t, int r, int b) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = ui.dp(l);
        lp.topMargin = ui.dp(t);
        lp.rightMargin = ui.dp(r);
        lp.bottomMargin = ui.dp(b);
        return lp;
    }

    /** Layout params for an inline outline button aligned with the row padding. */
    private LinearLayout.LayoutParams buttonLp(int l, int t, int r, int b) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.gravity = Gravity.START;
        lp.leftMargin = ui.dp(l);
        lp.topMargin = ui.dp(t);
        lp.rightMargin = ui.dp(r);
        lp.bottomMargin = ui.dp(b);
        return lp;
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

    private String versionName() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception e) {
            return "?";
        }
    }
}
