package com.droidextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.DialogInterface;
import android.content.Intent;
import android.graphics.Typeface;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.CompoundButton;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/**
 * Detailed settings, laid out like the desktop window's settings view: one
 * narrow centred column, a quiet page heading, small section captions above
 * hairline cards, and rows with the label on the left and the value (or the
 * control) on the right.  Every row is wired to the same {@link Prefs} the
 * desktop-style sheet uses, so changing something here is visible the next
 * time the cast view resumes.
 *
 * <p>This page only holds what is not needed in the middle of a cast: the
 * language, animations and auto-exit, the gear button size, the overlay's
 * per-item switches, touch authentication, keep-alive/logs and about.  Link
 * choice, the paired-PC list, fill-to-screen and screen direction live in
 * {@link CastPanelActivity}; the code shown when the PC asks to pair is
 * {@link PairActivity}.
 */
public class SettingsActivity extends Activity {

    /** Width of the centred column, in dp.  The host settings view is a narrow column too. */
    private static final int COLUMN_DP = 640;

    private Prefs prefs;
    private ShellUi ui;

    private CheckBox hudMaster;
    private final CheckBox[] hudChecks = new CheckBox[Prefs.HUD_ITEMS];

    private TextView secretState;
    private EditText secretInput;

    private TextView kaState;
    private LinearLayout logBox;
    private TextView logPath;

    private final Handler ticker = new Handler(Looper.getMainLooper());
    private final Runnable tick = new Runnable() {
        @Override public void run() {
            // Battery-optimisation state can change while the user is away in
            // the system dialog; re-read it every few seconds.
            refreshKeepAlive();
            ticker.postDelayed(this, 3000);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        prefs = new Prefs(this);
        Lang.set(Lang.resolve(prefs.lang(), getResources().getConfiguration().locale));
        ui = new ShellUi(this);
        hideSystemUi();
        LinearLayout column = buildUi();
        setContentView(buildRoot(column));
        // The entrance is played once per visit, not again when the activity is
        // merely re-created for a language change or a configuration change.
        if (savedInstanceState == null) {
            Anim.in(column, this, prefs);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        refreshKeepAlive();
        refreshSecretState();
        ticker.removeCallbacks(tick);
        ticker.post(tick);
    }

    @Override
    protected void onPause() {
        ticker.removeCallbacks(tick);
        super.onPause();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            hideSystemUi();
        }
    }

    /** Hide both system bars for real: edge-to-edge content, no black bands. */
    @SuppressWarnings("deprecation")
    private void hideSystemUi() {
        Window w = getWindow();
        View decor = w.getDecorView();
        decor.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
    }

    private FrameLayout buildRoot(LinearLayout column) {
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(ShellUi.BG);
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int colW = Math.min(ui.dp(COLUMN_DP), screenW);
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                colW, ViewGroup.LayoutParams.MATCH_PARENT, Gravity.CENTER_HORIZONTAL);
        root.addView(column, lp);
        return root;
    }

    // ------------------------------------------------------------------ layout

    private LinearLayout buildUi() {
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);

        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(ui.dp(10), ui.dp(4), ui.dp(16), 0);
        ImageButton back = ui.iconButton(R.drawable.ic_arrow_back, ShellUi.TEXT,
                Lang.t("返回", "Back"), 48);
        back.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                finish();
            }
        });
        bar.addView(back);
        bar.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));
        TextView brand = ui.text("DroidExtend", 11.5f, ShellUi.FAINT, false);
        bar.addView(brand, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        column.addView(bar, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setOverScrollMode(View.OVER_SCROLL_NEVER);

        LinearLayout content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        int side = ui.dp(24);
        content.setPadding(side, ui.dp(2), side, ui.dp(28));

        TextView title = ui.text(Lang.t("设置", "Settings"), 22f, ShellUi.TEXT, true);
        content.addView(title, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        TextView sub = ui.text(Lang.t("外观、输入与状态浮窗", "Appearance, input and the status overlay"),
                12.5f, ShellUi.DIM, false);
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        slp.topMargin = ui.dp(2);
        content.addView(sub, slp);

        buildGeneral(content);
        buildHud(content);
        buildTouch(content);
        buildLog(content);
        buildAbout(content);

        TextView footer = ui.footnote("DroidExtend · v" + versionName() + "\n"
                + Lang.t("设置保存在本机，重新打开应用后仍然生效。",
                "Settings are stored on this device and persist across launches."));
        footer.setGravity(Gravity.CENTER_HORIZONTAL);
        footer.setPadding(0, ui.dp(22), 0, ui.dp(8));
        content.addView(footer, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        scroll.addView(content, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        column.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        return column;
    }

    /** A section caption above a hairline card -- the host's .sec / .card pair. */
    private LinearLayout group(LinearLayout body, String title) {
        TextView t = ui.text(title, 12f, ShellUi.DIM, true);
        t.setLetterSpacing(0.04f);
        t.setPadding(ui.dp(5), ui.dp(18), 0, ui.dp(7));
        body.addView(t, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout card = ui.card();
        body.addView(card, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return card;
    }

    private LinearLayout.LayoutParams rowLp() {
        return new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    private void addRow(LinearLayout card, View v, boolean dividerAfter) {
        card.addView(v, rowLp());
        if (dividerAfter) {
            addDivider(card);
        }
    }

    private void addDivider(LinearLayout card) {
        View d = ui.divider();
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, ui.dp(1)));
        lp.leftMargin = ui.dp(ShellUi.ROW_PAD_DP);
        lp.rightMargin = ui.dp(ShellUi.ROW_PAD_DP);
        card.addView(d, lp);
    }

    private void addHint(LinearLayout card, String s, int bottomDp) {
        TextView h = ui.hint(s);
        int p = ui.dp(ShellUi.ROW_PAD_DP);
        h.setPadding(p, ui.dp(2), p, ui.dp(bottomDp));
        card.addView(h, rowLp());
    }

    // ------------------------------------------------------------------ 通用

    private void buildGeneral(LinearLayout body) {
        LinearLayout g = group(body, Lang.t("通用", "General"));

        addRow(g, ui.valueRow(Lang.t("语言", "Language"), Lang.label(prefs.lang()),
                new View.OnClickListener() {
                    @Override public void onClick(View v) {
                        pickLanguage();
                    }
                }), true);

        final CheckBox anim = ui.checkRow(Lang.t("界面动画", "Interface animations"),
                prefs.anim(), ShellUi.ROW_PAD_DP);
        anim.setOnCheckedChangeListener(new CompoundButton.OnCheckedChangeListener() {
            @Override public void onCheckedChanged(CompoundButton b, boolean on) {
                prefs.set(Prefs.ANIM, on);
                Anim.resetCache();
                AppLog.i("anim  界面动画 " + (on ? "开启" : "关闭"));
            }
        });
        addRow(g, anim, true);

        final CheckBox autoExit = ui.checkRow(
                Lang.t("断开连接后 5 秒自动退出", "Exit 5 seconds after the link drops"),
                prefs.autoExit(), ShellUi.ROW_PAD_DP);
        autoExit.setOnCheckedChangeListener(new CompoundButton.OnCheckedChangeListener() {
            @Override public void onCheckedChanged(CompoundButton b, boolean on) {
                prefs.set(Prefs.AUTO_EXIT, on);
                AppLog.i("auto  断开后自动退出 " + (on ? "开启" : "关闭"));
            }
        });
        addRow(g, autoExit, true);

        String[] gearNames = {
                Lang.t("小", "Small"), Lang.t("中", "Medium"),
                Lang.t("大", "Large"), Lang.t("特大", "Extra large")};
        int gearAt = Math.max(0, Math.min(gearNames.length - 1, prefs.gearSize()));
        addRow(g, ui.labeledRow(Lang.t("设置按钮大小", "Settings button size"),
                ui.radioRow(gearNames, gearAt, new ShellUi.Pick() {
                    @Override public void onPick(int index) {
                        prefs.setGearSize(index);
                        AppLog.i("ui    按钮大小 -> " + index);
                    }
                })), true);

        addRow(g, ui.valueRow(Lang.t("把按钮放回右上角", "Reset button position"),
                "", new View.OnClickListener() {
                    @Override public void onClick(View v) {
                        prefs.setGear(1f, 0f);
                        AppLog.i("ui    按钮位置复位");
                        ui.toast(Lang.t("已放回右上角", "Moved back to the top-right"));
                    }
                }), false);
    }

    private void pickLanguage() {
        final String[] codes = Lang.choices();
        String[] names = new String[codes.length];
        for (int i = 0; i < codes.length; i++) {
            names[i] = Lang.label(codes[i]);
        }
        new AlertDialog.Builder(this)
                .setTitle(Lang.t("语言", "Language"))
                .setItems(names, new DialogInterface.OnClickListener() {
                    @Override public void onClick(DialogInterface d, int which) {
                        String picked = codes[which];
                        if (picked.equals(prefs.lang())) {
                            return;
                        }
                        prefs.setLang(picked);
                        AppLog.i("lang  语言切换到 " + picked);
                        // Everything on this page was built in the old language;
                        // rebuilding is simpler and more reliable than walking
                        // the live view tree with a new set of strings.
                        recreate();
                    }
                })
                .show();
    }

    // ------------------------------------------------------------------ 状态浮窗

    private void buildHud(LinearLayout body) {
        LinearLayout g = group(body, Lang.t("状态浮窗", "Status overlay"));
        final boolean[] items = prefs.hudItems();

        hudMaster = ui.checkRow(Lang.t("显示状态浮窗", "Show status overlay"),
                prefs.showHud(), ShellUi.ROW_PAD_DP);
        addRow(g, hudMaster, true);

        String[] names = {
                Lang.t("分辨率与帧率", "Resolution & frame rate"),
                Lang.t("码率", "Bitrate"),
                Lang.t("延迟", "Latency"),
                Lang.t("编码信息", "Encoder info")};
        for (int i = 0; i < Prefs.HUD_ITEMS; i++) {
            final int index = i;
            CheckBox cb = ui.checkRow(names[i], items[i], ShellUi.ROW_PAD_DP + 14);
            cb.setOnCheckedChangeListener(new CompoundButton.OnCheckedChangeListener() {
                @Override public void onCheckedChanged(CompoundButton b, boolean on) {
                    prefs.setHudItem(index, on);
                    AppLog.i("hud   显示项 " + index + " -> " + on);
                }
            });
            hudChecks[i] = cb;
            addRow(g, cb, i < Prefs.HUD_ITEMS - 1);
        }

        addHint(g, Lang.t("取消勾选的项目不会在状态浮窗里显示；投屏时立即生效。",
                "Unticked items are left out of the status overlay; changes apply while casting."), 10);

        hudMaster.setOnCheckedChangeListener(new CompoundButton.OnCheckedChangeListener() {
            @Override public void onCheckedChanged(CompoundButton b, boolean on) {
                prefs.set(Prefs.SHOW_HUD, on);
                AppLog.i("hud   状态浮窗 -> " + on);
                applyHudEnabled(on);
            }
        });
        applyHudEnabled(prefs.showHud());
    }

    private void applyHudEnabled(boolean on) {
        for (CheckBox cb : hudChecks) {
            if (cb == null) {
                continue;
            }
            cb.setEnabled(on);
            cb.setAlpha(on ? 1f : 0.38f);
        }
    }

    // ------------------------------------------------------------------ 触摸

    private void buildTouch(LinearLayout body) {
        LinearLayout g = group(body, Lang.t("触摸", "Touch"));

        TextView help = ui.hint(Lang.t(
                "单指点击　　　　单击左键\n"
                + "单指连点两下　　双击左键\n"
                + "单指拖动　　　　按住左键拖动（选中、移动窗口、拉选框）\n"
                + "单指长按半秒　　单击右键\n"
                + "双指上下滑动　　滚轮\n"
                + "双指快速轻点　　单击右键\n"
                + "\n"
                + "手指落下时那一点点抖动不会被当成拖动，点一下就是点一下。"
                + "拖动的位置按画面帧率发送（约每秒 60 次），并且只发最新的那一个；"
                + "但按下、抬起、右键、滚轮一个都不会少。"
                + "连点两下要落在同一处附近才算双击，程序会把第二下对齐到第一下的位置。",
                "one finger, tap          left click\n"
                + "one finger, tap twice    left double-click\n"
                + "one finger, drag         drag with the left button (select, move a\n"
                + "                         window, drag a box)\n"
                + "one finger, hold 1/2 s   right click\n"
                + "two fingers, slide       wheel\n"
                + "two fingers, quick tap   right click\n"
                + "\n"
                + "The wobble of a finger landing is not treated as a drag: a tap is a "
                + "tap. Drag positions go out at the frame rate (about 60 a second) and "
                + "only the newest one is sent, but presses, releases, right clicks and "
                + "wheel turns are never dropped. Two taps count as a double-click only "
                + "when they land near each other, and the second one is snapped onto "
                + "the first."));
        int p = ui.dp(ShellUi.ROW_PAD_DP);
        help.setPadding(p, ui.dp(10), p, ui.dp(10));
        g.addView(help, rowLp());
        addDivider(g);

        g.addView(ui.subTitle(Lang.t("触摸认证（可选）", "Touch authentication (optional)")), rowLp());
        addHint(g, Lang.t("填入与电脑端相同的 64 位十六进制密钥后，触摸输入会要求先通过认证。",
                "With the same 64-character hex key as the PC, touch input must authenticate before it is accepted."), 4);

        secretState = ui.text(secretStateText(), 12.5f, ShellUi.DIM, false);
        secretState.setPadding(p, ui.dp(4), p, ui.dp(4));
        g.addView(secretState, rowLp());

        secretInput = ui.input(Lang.t("64 位十六进制密钥", "64-character hex key"),
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                        | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD);
        secretInput.setTypeface(Typeface.MONOSPACE);
        LinearLayout.LayoutParams ilp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        ilp.leftMargin = p;
        ilp.rightMargin = p;
        ilp.topMargin = ui.dp(2);
        ilp.bottomMargin = ui.dp(8);
        g.addView(secretInput, ilp);

        LinearLayout btns = new LinearLayout(this);
        btns.setOrientation(LinearLayout.HORIZONTAL);
        btns.setGravity(Gravity.CENTER_VERTICAL);
        Button save = ui.button(Lang.t("保存密钥", "Save key"));
        save.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                saveSecret();
            }
        });
        Button clear = ui.textButton(Lang.t("清除密钥", "Clear key"));
        clear.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                clearSecret();
            }
        });
        btns.addView(save, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        clp.leftMargin = ui.dp(6);
        btns.addView(clear, clp);
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        blp.leftMargin = p;
        blp.rightMargin = p;
        blp.topMargin = ui.dp(2);
        blp.bottomMargin = ui.dp(10);
        g.addView(btns, blp);
    }

    private String secretStateText() {
        byte[] parsed = TouchAuth.parseSecret(prefs.touchSecret());
        if (parsed == null) {
            return Lang.t("当前：未设置（旧版未认证行为）",
                    "Current: not set (legacy unauthenticated behaviour)");
        }
        return Lang.t("当前：已设置 · 指纹 ", "Current: set · fingerprint ")
                + TouchAuth.fingerprint(parsed);
    }

    private void refreshSecretState() {
        if (secretState != null) {
            secretState.setText(secretStateText());
        }
    }

    private void saveSecret() {
        String raw = secretInput.getText().toString();
        byte[] parsed = TouchAuth.parseSecret(raw);
        if (parsed == null) {
            ui.toast(Lang.t("密钥格式错误：需要 64 位十六进制字符",
                    "Invalid key: 64 hex characters required"));
            return;
        }
        String canonical = TouchAuth.formatSecret(parsed);
        prefs.setTouchSecret(canonical);
        secretInput.setText("");
        refreshSecretState();
        AppLog.i("auth  触摸认证密钥已保存");
        ui.toast(Lang.t("密钥已保存", "Key saved"));
    }

    private void clearSecret() {
        prefs.setTouchSecret("");
        secretInput.setText("");
        refreshSecretState();
        AppLog.i("auth  触摸认证密钥已清除");
        ui.toast(Lang.t("密钥已清除，恢复旧版兼容行为", "Key cleared, back to legacy behaviour"));
    }

    // ------------------------------------------------------------------ 后台与日志

    private void buildLog(LinearLayout body) {
        LinearLayout g = group(body, Lang.t("后台与日志", "Background & logs"));
        g.addView(ui.subTitle(Lang.t("保持连接", "Keep the link alive")), rowLp());

        kaState = ui.text("", 12.5f, ShellUi.DIM, false);
        kaState.setLineSpacing(0, 1.2f);
        int p = ui.dp(ShellUi.ROW_PAD_DP);
        kaState.setPadding(p, ui.dp(2), p, ui.dp(6));
        g.addView(kaState, rowLp());
        refreshKeepAlive();

        LinearLayout btns = new LinearLayout(this);
        btns.setOrientation(LinearLayout.HORIZONTAL);
        btns.setGravity(Gravity.CENTER_VERTICAL);
        Button start = ui.button(Lang.t("自启动白名单", "Auto-start whitelist"));
        start.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                Intent i = KeepAlive.autostartIntent(SettingsActivity.this);
                if (i == null) {
                    i = KeepAlive.detailsIntent(SettingsActivity.this);
                }
                openSettings(i);
            }
        });
        Button power = ui.button(Lang.t("省电设置", "Battery optimisation"));
        power.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                openSettings(KeepAlive.batteryIntent(SettingsActivity.this));
            }
        });
        btns.addView(start, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        blp.leftMargin = ui.dp(8);
        btns.addView(power, blp);
        LinearLayout.LayoutParams btlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        btlp.leftMargin = p;
        btlp.rightMargin = p;
        btlp.topMargin = ui.dp(2);
        btlp.bottomMargin = ui.dp(8);
        g.addView(btns, btlp);

        addHint(g, keepAliveHint(), 10);
        addDivider(g);

        CheckBox logCheck = ui.checkRow(Lang.t("把日志写到文件", "Write logs to a file"),
                prefs.logging(), ShellUi.ROW_PAD_DP);
        addRow(g, logCheck, true);

        logBox = new LinearLayout(this);
        logBox.setOrientation(LinearLayout.VERTICAL);
        logBox.setVisibility(prefs.logging() ? View.VISIBLE : View.GONE);
        logPath = ui.footnote("");
        logPath.setTextIsSelectable(true);
        logPath.setPadding(p, ui.dp(8), p, ui.dp(4));
        logBox.addView(logPath, rowLp());
        Button clear = ui.button(Lang.t("清空日志", "Clear log"));
        clear.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                AppLog.clear();
                AppLog.i("log   用户清空了日志文件");
                refreshLogPath();
                ui.toast(Lang.t("已清空日志", "Log cleared"));
            }
        });
        LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        clp.leftMargin = p;
        clp.rightMargin = p;
        clp.bottomMargin = ui.dp(10);
        logBox.addView(clear, clp);
        g.addView(logBox, rowLp());
        refreshLogPath();

        logCheck.setOnCheckedChangeListener(new CompoundButton.OnCheckedChangeListener() {
            @Override public void onCheckedChanged(CompoundButton b, boolean on) {
                prefs.set(Prefs.LOGGING, on);
                AppLog.setEnabled(on);
                AppLog.i("log   日志文件 " + (on ? "开启" : "关闭"));
                logBox.setVisibility(on ? View.VISIBLE : View.GONE);
                refreshLogPath();
            }
        });
    }

    private void refreshLogPath() {
        if (logPath == null) {
            return;
        }
        String path = AppLog.path();
        if (path == null || path.isEmpty()) {
            path = "DroidExtend.log";
        }
        logPath.setText(Lang.t("日志文件：", "Log file: ") + "\n" + path);
    }

    private void refreshKeepAlive() {
        if (kaState == null) {
            return;
        }
        kaState.setText(KeepAlive.stateText(this));
        kaState.setTextColor(KeepAlive.batteryRestricted(this) ? ShellUi.HUD_WARN : ShellUi.DIM);
    }

    /** The words under the keep-alive buttons, same as the cast sheet's. */
    private String keepAliveHint() {
        String lock = Lang.t(
                "在「最近任务」里把本应用下拉锁定，按「清理全部」时才不会被一起清掉。",
                "Lock this app in the recents list (pull its card down) so \"clear all\" spares it.");
        if (!KeepAlive.isStrictVendor()) {
            return lock;
        }
        return Lang.t(
                "这台手机的系统对后台管得比较严，建议同时把本应用加进自启动白名单。",
                "This phone's system manages background apps strictly -- also add us to its auto-start whitelist.")
                + "\n" + lock;
    }

    private void openSettings(Intent i) {
        if (i == null) {
            return;
        }
        try {
            startActivity(i);
        } catch (Throwable t) {
            AppLog.w("ui    打不开设置页", t);
            ui.toast(Lang.t("这台手机没有这个设置页", "This phone has no such settings page"));
        }
    }

    // ------------------------------------------------------------------ 关于

    private void buildAbout(LinearLayout body) {
        LinearLayout g = group(body, Lang.t("关于", "About"));
        addRow(g, ui.valueRow(Lang.t("版本", "Version"), "v" + versionName(), null), true);
        addRow(g, ui.valueRow(Lang.t("检查更新", "Check for updates"), "",
                new View.OnClickListener() {
                    @Override public void onClick(View v) {
                        startActivity(new Intent(SettingsActivity.this, UpdateActivity.class));
                    }
                }), true);
        addRow(g, ui.valueRow(Lang.t("开源许可与致谢", "Licences & thanks"),
                Lang.t("查看", "View"), new View.OnClickListener() {
                    @Override public void onClick(View v) {
                        showLicences();
                    }
                }), false);
    }

    private void showLicences() {
        String message = Lang.t(
                "DroidExtend 安卓端的界面与功能由项目自行实现，使用 Android 平台自带的组件，未打包第三方界面或网络库。\n\n"
                        + "感谢所有使用、反馈并帮助改进 DroidExtend 的人。",
                "The Android interface and features of DroidExtend are implemented by the project itself, "
                        + "using components that ship with the Android platform. No third-party UI or networking "
                        + "libraries are bundled.\n\nThanks to everyone who uses DroidExtend, reports problems and helps improve it.");
        new AlertDialog.Builder(this)
                .setTitle(Lang.t("开源许可与致谢", "Licences & thanks"))
                .setMessage(message)
                .setPositiveButton(Lang.t("好", "OK"), null)
                .show();
    }

    private String versionName() {
        try {
            String v = getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
            return v == null ? "?" : v;
        } catch (Throwable t) {
            return "?";
        }
    }
}
