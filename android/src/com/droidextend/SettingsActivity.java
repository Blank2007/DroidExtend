package com.droidextend;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Bundle;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/**
 * Detailed phone settings — interface shell only.
 *
 * <p>This screen exists so the layout can be reviewed on a real device: every
 * control paints its own state and nothing else.  No preference is written, no
 * service is called, and the casting sheet in MainActivity does not know about
 * it yet.  Wiring it up is a later stage.
 */
public final class SettingsActivity extends Activity {

    private ShellUi ui;

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        AppLog.init(this);
        ui = new ShellUi(this);
        setContentView(build());
    }

    private View build() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(ShellUi.BG);
        root.addView(buildHeader());

        ScrollView sv = new ScrollView(this);
        sv.setFillViewport(true);
        sv.setVerticalScrollBarEnabled(false);
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(ui.dp(20), ui.dp(0), ui.dp(20), ui.dp(30));
        fillBody(body);
        sv.addView(body, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // On a wide screen (landscape phone, tablet) keep the reading column at
        // a comfortable width instead of stretching a row across the whole panel.
        LinearLayout host = new LinearLayout(this);
        host.setOrientation(LinearLayout.VERTICAL);
        host.setGravity(Gravity.CENTER_HORIZONTAL);
        int w = getResources().getDisplayMetrics().widthPixels;
        host.addView(sv, new LinearLayout.LayoutParams(
                Math.min(w, ui.dp(760)), ViewGroup.LayoutParams.MATCH_PARENT));
        root.addView(host, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        return root;
    }

    private View buildHeader() {
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(ui.dp(12), ui.dp(14), ui.dp(20), ui.dp(10));

        TextView back = ui.text("‹", 30f, ShellUi.TEXT, false);
        back.setGravity(Gravity.CENTER);
        back.setPadding(ui.dp(12), 0, ui.dp(12), ui.dp(2));
        back.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                finish();
            }
        });
        bar.addView(back);

        TextView title = ui.text("详细设置", 19f, ShellUi.TEXT, true);
        LinearLayout.LayoutParams tl = new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        tl.leftMargin = ui.dp(4);
        bar.addView(title, tl);

        TextView tag = ui.text("界面空壳", 11f, ShellUi.DIM, false);
        tag.setBackground(ui.round(ShellUi.CHIP, 20f, 0));
        tag.setPadding(ui.dp(9), ui.dp(4), ui.dp(9), ui.dp(4));
        bar.addView(tag);
        return bar;
    }

    private void fillBody(LinearLayout body) {
        TextView note = ui.text("界面空壳预览 · 以下控件仅展示布局，尚未接入功能。",
                12f, ShellUi.FAINT, false);
        body.addView(note);

        buildGeneral(body);
        buildPicture(body);
        buildTouch(body);
        buildWireless(body);
        buildLog(body);
        buildAbout(body);

        TextView footer = ui.text("DroidExtend · 手机端详细设置（界面空壳）", 11.5f, ShellUi.FAINT, false);
        footer.setGravity(Gravity.CENTER);
        footer.setPadding(0, ui.dp(26), 0, 0);
        body.addView(footer);
    }

    // ------------------------------------------------------------------ groups

    private void buildGeneral(LinearLayout body) {
        LinearLayout g = group(body, "通用");
        g.addView(ui.valueRow("语言", "简体中文  ›", stub("语言切换")));
        add(g, ui.checkRow("界面动画", true), 0);
        add(g, ui.checkRow("断开连接后 5 秒自动退出", true), 2);
    }

    private void buildPicture(LinearLayout body) {
        LinearLayout g = group(body, "画面");
        add(g, ui.checkRow("状态浮窗（码率 / 帧率 / 延迟）", true), 0);
        add(g, ui.checkRow("让画面铺满屏幕（裁掉多余边缘）", false), 2);

        add(g, ui.segTitle("屏幕方向"), 0);
        add(g, ui.segment(new String[]{"跟随系统", "一直横屏", "一直竖屏"}, 0, pickStub()), 4);

        add(g, ui.segTitle("设置按钮大小"), 0);
        add(g, ui.segment(new String[]{"小", "中", "大", "特大"}, 1, pickStub()), 10);

        Button reset = ui.button("把按钮放回右上角");
        reset.setOnClickListener(stub("按钮归位"));
        add(g, reset, 2);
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
        add(g, help, 2);

        add(g, ui.segTitle("触摸认证（可选）"), 0);
        add(g, ui.hint("填入与电脑端相同的 64 位十六进制密钥后，触摸输入会要求先通过认证。"), 8);

        EditText secret = ui.input("64 位十六进制密钥",
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        secret.setTypeface(Typeface.MONOSPACE);
        add(g, secret, 8);

        Button save = ui.button("保存密钥");
        save.setOnClickListener(stub("保存密钥"));
        add(g, save, 2);
    }

    private void buildWireless(LinearLayout body) {
        LinearLayout g = group(body, "无线连接");
        g.addView(ui.valueRow("本机名称", "Xiaomi 24091RPADC（演示）", null));
        g.addView(ui.valueRow("配对码", "482 913", null));
        add(g, ui.hint("在电脑端的「无线」设备列表里输入这 6 位配对码，120 秒内有效。演示数据。"), 2);

        add(g, ui.segTitle("手动输入电脑地址"), 0);
        EditText ip = ui.input("192.168.1.10:27185",
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        ip.setTypeface(Typeface.MONOSPACE);
        add(g, ip, 8);
        Button connect = ui.button("连接");
        connect.setOnClickListener(stub("手动连接"));
        add(g, connect, 6);

        g.addView(ui.valueRow("已配对电脑", "未配对  ›", stub("已配对电脑")));
        Button page = ui.button("打开无线连接页（重新配对 / 切换电脑）");
        page.setOnClickListener(stub("无线连接页"));
        add(g, page, 2);
    }

    private void buildLog(LinearLayout body) {
        LinearLayout g = group(body, "后台与日志");
        add(g, ui.segTitle("保持连接"), 0);

        LinearLayout btns = new LinearLayout(this);
        btns.setOrientation(LinearLayout.HORIZONTAL);
        Button start = ui.button("自启动白名单");
        start.setOnClickListener(stub("自启动白名单"));
        Button power = ui.button("省电设置");
        power.setOnClickListener(stub("省电设置"));
        LinearLayout.LayoutParams bl = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        bl.rightMargin = ui.dp(8);
        btns.addView(start, bl);
        btns.addView(power, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        add(g, btns, 4);

        add(g, ui.checkRow("把日志写到文件", false), 0);
        String path = AppLog.path();
        add(g, ui.hint("日志文件：" + (path.isEmpty() ? "DroidExtend.log" : path)), 6);

        Button clear = ui.button("清空日志");
        clear.setOnClickListener(stub("清空日志"));
        add(g, clear, 2);
    }

    private void buildAbout(LinearLayout body) {
        LinearLayout g = group(body, "关于");
        g.addView(ui.valueRow("版本", "v" + versionName(), null));
        Button update = ui.button("检查更新");
        update.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                ui.toast("界面空壳：应用内检查更新、下载与安装将在后续阶段接入");
            }
        });
        add(g, update, 6);
        g.addView(ui.valueRow("开源许可与致谢", "查看  ›", stub("开源许可")));
    }

    // ------------------------------------------------------------------ helpers

    private LinearLayout group(LinearLayout body, String title) {
        TextView t = ui.text(title, 12.5f, ShellUi.DIM, true);
        t.setPadding(0, ui.dp(20), 0, ui.dp(6));
        body.addView(t);
        LinearLayout c = ui.card();
        body.addView(c);
        return c;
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

    private String versionName() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception e) {
            return "?";
        }
    }
}
