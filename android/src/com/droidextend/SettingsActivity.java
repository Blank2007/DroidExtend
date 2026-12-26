package com.droidextend;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.util.DisplayMetrics;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/**
 * Detailed settings, laid out like the desktop window's settings view: a
 * category rail on the left (通用 / 状态浮窗 / 触摸 / 后台与日志 / 关于) and,
 * on the right, the scrolling page of the selected category.  There are no
 * dialogs and no separate pages for settings: the language choice is a pair
 * of inline radios, the update controls live inside the 关于 page
 * ({@link UpdatePane}), and 开源许可与致谢 is a subpage of that page with a
 * "‹ 返回" link, shown in the same right-hand pane.
 *
 * <p>Every control writes the same {@link Prefs} the cast view and the sheet
 * read, so a change here is visible the next time they resume.  The status
 * overlay page carries a live preview built by the very
 * {@link ShellUi#hudSnapshot} formatter the sheet uses and fed from
 * {@link Live}: while casting it shows the real read-out (fps, bitrate,
 * latency, encoder note), and only when nothing is being cast does it fall
 * back to a sample, with a footnote saying so.
 *
 * <p>Link choice, the paired-PC list, fill-to-screen and screen direction
 * live in {@link CastPanelActivity}; the code shown when the PC asks to pair
 * is {@link PairActivity}.
 */
public class SettingsActivity extends Activity {

    /** Width of the category rail, in dp (the host settings' narrow nav column). */
    private static final int NAV_DP = 196;
    /** Narrower rail for small windows (a phone held in portrait). */
    private static final int NAV_COMPACT_DP = 144;
    /** Longest comfortable reading measure for a detail page, in dp. */
    private static final int PAGE_MAX_DP = 720;
    /** Window width below which rail, paddings and rows tighten up, in dp. */
    private static final int COMPACT_DP = 600;
    private static final long TICK_MS = 500;
    private static final int KA_EVERY_TICKS = 6;

    private static final int PAGE_GENERAL = 0;
    private static final int PAGE_HUD = 1;
    private static final int PAGE_TOUCH = 2;
    private static final int PAGE_LOG = 3;
    private static final int PAGE_ABOUT = 4;
    private static final int PAGE_COUNT = 5;
    /** Intent "page" values, in rail order. */
    private static final String[] PAGE_KEYS = {"general", "hud", "touch", "log", "about"};

    private Prefs prefs;
    private ShellUi ui;
    private boolean compact;
    private int builtWidth;

    // Two-pane shell.
    private final LinearLayout[] navItems = new LinearLayout[PAGE_COUNT];
    private final TextView[] navLabels = new TextView[PAGE_COUNT];
    private final View[] navBars = new View[PAGE_COUNT];
    private final LinearLayout[] pages = new LinearLayout[PAGE_COUNT];
    private ScrollView scroll;
    private int currentPage = -1;

    // 状态浮窗.
    private CheckBox hudMaster;
    private final CheckBox[] hudChecks = new CheckBox[Prefs.HUD_ITEMS];
    private TextView hudPreview;
    private TextView hudSampleNote;
    private String hudSig = "";

    // 触摸.
    private TextView secretState;
    private EditText secretInput;

    // 后台与日志.
    private TextView kaState;
    private LinearLayout logBox;
    private TextView logPath;

    // 关于.
    private UpdatePane updatePane;
    private LinearLayout aboutMain;
    private LinearLayout aboutLicences;
    private boolean licencesShown;

    /** Sample read-out shown only while nothing is being cast (with a note). */
    private static Stats sampleStats() {
        Stats s = new Stats();
        s.width = 2560;
        s.height = 1600;
        s.fps = 60;
        s.streamFps = 60;
        s.shownFps = 60;
        s.mbps = 6.25;
        s.latencyMs = 6;
        s.streaming = true;
        return s;
    }

    private static final Stats HUD_SAMPLE = sampleStats();
    private static final String HUD_SAMPLE_NOTE = "NVENC VBR Q18";

    private int kaTicks;
    private final Handler ticker = new Handler(Looper.getMainLooper());
    private final Runnable tick = new Runnable() {
        @Override public void run() {
            // The preview follows the very Stats the cast view publishes, so
            // it keeps moving while MainActivity sits paused behind this page.
            if (currentPage == PAGE_HUD) {
                refreshHudPreview();
            }
            // Battery-optimisation state can change while the user is away in
            // the system dialog; re-read it every few seconds.
            if (++kaTicks >= KA_EVERY_TICKS) {
                kaTicks = 0;
                refreshKeepAlive();
            }
            ticker.postDelayed(this, TICK_MS);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        prefs = new Prefs(this);
        Lang.set(Lang.resolve(prefs.lang(), getResources().getConfiguration().locale));
        ui = new ShellUi(this);
        hideSystemUi();
        applyOrientation();
        FrameLayout root = buildRoot();
        setContentView(root);
        // The entrance plays once per visit, not again when the activity is
        // merely re-created for a language change or a configuration change.
        if (savedInstanceState == null) {
            Anim.in(root, this, prefs);
        }
        // "page" selects the category (the update prompt opens "about" with
        // "check_update"); unknown or missing values fall back to 通用.
        Intent intent = getIntent();
        String page = null;
        boolean checkUpdate = false;
        if (intent != null) {
            try {
                page = intent.getStringExtra("page");
                checkUpdate = intent.getBooleanExtra("check_update", false);
            } catch (Throwable ignored) {
                // A malformed intent just means the default page.
            }
        }
        int start = pageIndex(page);
        if (start < 0 && checkUpdate) {
            start = PAGE_ABOUT;
        }
        selectPage(start < 0 ? PAGE_GENERAL : start, false);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        if (intent == null) {
            return;
        }
        int start = pageIndex(intent.getStringExtra("page"));
        if (start < 0 && intent.getBooleanExtra("check_update", false)) {
            start = PAGE_ABOUT;
        }
        if (start >= 0) {
            selectPage(start, true);
        }
        if (updatePane != null) {
            updatePane.onResume();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        refreshKeepAlive();
        refreshSecretState();
        syncHudControls();
        if (currentPage == PAGE_HUD) {
            refreshHudPreview();
        }
        if (updatePane != null) {
            updatePane.onResume();
        }
        kaTicks = 0;
        ticker.removeCallbacks(tick);
        ticker.post(tick);
    }

    @Override
    protected void onPause() {
        ticker.removeCallbacks(tick);
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        ticker.removeCallbacksAndMessages(null);
        if (updatePane != null) {
            updatePane.onDestroy();
        }
        super.onDestroy();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            hideSystemUi();
        }
    }

    @Override
    public void onConfigurationChanged(Configuration cfg) {
        super.onConfigurationChanged(cfg);
        hideSystemUi();
        int w = getResources().getDisplayMetrics().widthPixels;
        if (w != builtWidth) {
            // Rail width and reading measure were laid out for the old width:
            // rebuild for the new one.  Prefs keep every value.
            recreate();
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

    /** Follow the same screen-direction preference as the cast view. */
    private void applyOrientation() {
        String mode = prefs.orientation();
        int want = ActivityInfo.SCREEN_ORIENTATION_FULL_USER;
        if (Prefs.ORIENT_PORTRAIT.equals(mode)) {
            want = ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT;
        } else if (Prefs.ORIENT_LANDSCAPE.equals(mode)) {
            want = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE;
        }
        try {
            if (getRequestedOrientation() != want) {
                setRequestedOrientation(want);
            }
        } catch (Throwable t) {
            AppLog.i("settings  设置方向失败: " + t);
        }
    }

    // ------------------------------------------------------------------ two-pane shell

    private FrameLayout buildRoot() {
        DisplayMetrics dm = getResources().getDisplayMetrics();
        builtWidth = dm.widthPixels;
        int screenW = builtWidth;
        compact = screenW < ui.dp(COMPACT_DP);

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(ShellUi.BG);

        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        root.addView(column, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // ---- top bar: back + title (the host settings' .head) ----------------
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(ui.dp(compact ? 6 : 12), ui.dp(8), ui.dp(compact ? 14 : 22), ui.dp(6));
        ImageButton back = ui.iconButton(R.drawable.ic_arrow_back, ShellUi.TEXT,
                Lang.t("返回", "Back"), 44);
        back.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                finish();
            }
        });
        bar.addView(back);
        TextView title = ui.text(Lang.t("设置", "Settings"), 16f, ShellUi.TEXT, true);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tlp.leftMargin = ui.dp(compact ? 4 : 8);
        bar.addView(title, tlp);
        bar.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));
        TextView brand = ui.text("DroidExtend", 11.5f, ShellUi.FAINT, false);
        bar.addView(brand);
        column.addView(bar, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        View hair = new View(this);
        hair.setBackgroundColor(ShellUi.HAIR);
        column.addView(hair, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, ui.dp(1))));

        // ---- body: category rail | scrolling detail pane ---------------------
        int navW = ui.dp(compact ? NAV_COMPACT_DP : NAV_DP);
        int dividerW = Math.max(1, ui.dp(1));
        int rightW = Math.max(1, screenW - navW - dividerW);
        int hpad = ui.dp(rightW < ui.dp(460) ? 14 : 28);
        int pageW = Math.max(ui.dp(180), Math.min(ui.dp(PAGE_MAX_DP), rightW - hpad * 2));

        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.HORIZONTAL);

        LinearLayout rail = new LinearLayout(this);
        rail.setOrientation(LinearLayout.VERTICAL);
        rail.setPadding(ui.dp(compact ? 8 : 12), ui.dp(14), ui.dp(compact ? 8 : 12), ui.dp(14));
        buildRail(rail);
        body.addView(rail, new LinearLayout.LayoutParams(navW, ViewGroup.LayoutParams.MATCH_PARENT));

        View sep = new View(this);
        sep.setBackgroundColor(ShellUi.HAIR);
        body.addView(sep, new LinearLayout.LayoutParams(dividerW, ViewGroup.LayoutParams.MATCH_PARENT));

        FrameLayout rightHost = new FrameLayout(this);
        scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setOverScrollMode(View.OVER_SCROLL_IF_CONTENT_SCROLLS);

        LinearLayout outer = new LinearLayout(this);
        outer.setOrientation(LinearLayout.VERTICAL);
        outer.setGravity(Gravity.CENTER_HORIZONTAL);
        outer.setPadding(0, ui.dp(16), 0, ui.dp(30));

        LinearLayout stack = new LinearLayout(this);
        stack.setOrientation(LinearLayout.VERTICAL);
        pages[PAGE_GENERAL] = newPage();
        pages[PAGE_HUD] = newPage();
        pages[PAGE_TOUCH] = newPage();
        pages[PAGE_LOG] = newPage();
        pages[PAGE_ABOUT] = newPage();
        buildGeneral(pages[PAGE_GENERAL]);
        buildHud(pages[PAGE_HUD]);
        buildTouch(pages[PAGE_TOUCH]);
        buildLog(pages[PAGE_LOG]);
        buildAbout(pages[PAGE_ABOUT]);
        for (int i = 0; i < PAGE_COUNT; i++) {
            pages[i].setVisibility(View.GONE);
            stack.addView(pages[i], new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        }
        outer.addView(stack, new LinearLayout.LayoutParams(pageW, ViewGroup.LayoutParams.WRAP_CONTENT));
        scroll.addView(outer, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        rightHost.addView(scroll, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        body.addView(rightHost, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));

        column.addView(body, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        return root;
    }

    private void buildRail(LinearLayout rail) {
        String[] names = {
                Lang.t("通用", "General"),
                Lang.t("状态浮窗", "Status overlay"),
                Lang.t("触摸", "Touch"),
                Lang.t("后台与日志", "Background & logs"),
                Lang.t("关于", "About")};
        float sp = compact ? 13f : 14f;
        for (int i = 0; i < PAGE_COUNT; i++) {
            final int index = i;
            LinearLayout item = new LinearLayout(this);
            item.setOrientation(LinearLayout.HORIZONTAL);
            item.setGravity(Gravity.CENTER_VERTICAL);
            item.setMinimumHeight(ui.dp(compact ? 42 : 44));
            item.setPadding(ui.dp(8), ui.dp(4), ui.dp(8), ui.dp(4));
            item.setClickable(true);
            item.setFocusable(true);
            View barMark = new View(this);
            GradientDrawable markBg = new GradientDrawable();
            markBg.setColor(ShellUi.ACCENT);
            markBg.setCornerRadius(ui.dp(1.5f));
            barMark.setBackground(markBg);
            item.addView(barMark, new LinearLayout.LayoutParams(ui.dp(3), ui.dp(18)));
            TextView label = ui.text(names[i], sp, ShellUi.DIM, false);
            label.setMaxLines(2);
            LinearLayout.LayoutParams llp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            llp.leftMargin = ui.dp(10);
            item.addView(label, llp);
            LinearLayout.LayoutParams ilp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            ilp.bottomMargin = ui.dp(2);
            rail.addView(item, ilp);
            item.setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View v) {
                    selectPage(index, true);
                }
            });
            navItems[i] = item;
            navLabels[i] = label;
            navBars[i] = barMark;
        }
    }

    /** Selected rail item: lifted charcoal pill, accent bar, primary ink. */
    private void styleNav() {
        Typeface medium = Typeface.create("sans-serif-medium", Typeface.NORMAL);
        Typeface regular = Typeface.create("sans-serif", Typeface.NORMAL);
        for (int i = 0; i < PAGE_COUNT; i++) {
            boolean on = i == currentPage;
            navLabels[i].setTextColor(on ? ShellUi.TEXT : ShellUi.DIM);
            navLabels[i].setTypeface(on ? medium : regular);
            navBars[i].setVisibility(on ? View.VISIBLE : View.INVISIBLE);
            navItems[i].setBackground(ui.ripple(on ? ShellUi.SEG_ON : 0, 8f,
                    on ? 0x1FFFFFFF : 0x14FFFFFF));
        }
    }

    private void selectPage(int index, boolean animate) {
        if (index < 0 || index >= PAGE_COUNT) {
            index = PAGE_GENERAL;
        }
        if (index == currentPage) {
            if (index == PAGE_ABOUT && licencesShown) {
                showLicences(false);
            }
            return;
        }
        int previous = currentPage;
        currentPage = index;
        licencesShown = false;
        for (int i = 0; i < PAGE_COUNT; i++) {
            pages[i].setVisibility(i == index ? View.VISIBLE : View.GONE);
        }
        styleNav();
        applyLicences(false);
        if (scroll != null) {
            scroll.scrollTo(0, 0);
        }
        if (index == PAGE_HUD) {
            refreshHudPreview();
        } else if (index == PAGE_LOG) {
            refreshKeepAlive();
        } else if (index == PAGE_TOUCH) {
            refreshSecretState();
        }
        View page = pages[index];
        page.animate().cancel();
        if (animate && previous >= 0 && Anim.allowed(this, prefs)) {
            page.setAlpha(0f);
            page.animate().alpha(1f).setDuration(Anim.ms(this, 140)).start();
        } else {
            page.setAlpha(1f);
        }
    }

    private static int pageIndex(String key) {
        if (key == null) {
            return -1;
        }
        for (int i = 0; i < PAGE_COUNT; i++) {
            if (PAGE_KEYS[i].equals(key)) {
                return i;
            }
        }
        return -1;
    }

    private LinearLayout newPage() {
        LinearLayout p = new LinearLayout(this);
        p.setOrientation(LinearLayout.VERTICAL);
        return p;
    }

    private void pageHeader(LinearLayout page, String title, String desc) {
        page.addView(ui.text(title, 18f, ShellUi.TEXT, true), rowLp());
        if (desc != null && !desc.isEmpty()) {
            TextView d = ui.text(desc, 12.5f, ShellUi.DIM, false);
            d.setLineSpacing(0f, 1.3f);
            LinearLayout.LayoutParams lp = rowLp();
            lp.topMargin = ui.dp(4);
            page.addView(d, lp);
        }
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

    /**
     * A label with its control in the host's two-column grid.  In a narrow
     * window the label sits above the control so a group of radios still fits.
     */
    private View rowWithLabel(String label, View control) {
        if (!compact) {
            return ui.labeledRow(label, control);
        }
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        int p = ui.dp(ShellUi.ROW_PAD_DP);
        box.setPadding(0, ui.dp(8), 0, ui.dp(6));
        TextView l = ui.text(label, 13f, ShellUi.DIM, false);
        l.setPadding(p, 0, p, ui.dp(2));
        box.addView(l, rowLp());
        LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        clp.leftMargin = ui.dp(4);
        box.addView(control, clp);
        return box;
    }

    // ------------------------------------------------------------------ 通用

    private void buildGeneral(LinearLayout page) {
        pageHeader(page, Lang.t("通用", "General"),
                Lang.t("界面语言、动画与设置按钮。", "Language, motion and the settings button."));
        LinearLayout g = ui.card();
        LinearLayout.LayoutParams glp = rowLp();
        glp.topMargin = ui.dp(16);
        page.addView(g, glp);

        // Language: two inline radios (no dialog).  "auto" shows the language
        // it resolves to; tapping one stores it explicitly.
        String effective = Lang.resolve(prefs.lang(), getResources().getConfiguration().locale);
        String[] langNames = {"简体中文", "English"};
        int langAt = Lang.EN.equals(effective) ? 1 : 0;
        LinearLayout langRadios = ui.radioRow(langNames, langAt, new ShellUi.Pick() {
            @Override public void onPick(int index) {
                String picked = index == 1 ? Lang.EN : Lang.ZH;
                if (picked.equals(prefs.lang())) {
                    return;
                }
                prefs.setLang(picked);
                AppLog.i("lang  语言切换到 " + picked);
                // Every label on the page was built in the old language:
                // rebuilding is simpler and safer than retranslating the tree.
                recreate();
            }
        });
        addRow(g, rowWithLabel(Lang.t("语言", "Language"), langRadios), true);

        final CheckBox anim = ui.checkRow(Lang.t("界面动画", "Interface animations"),
                prefs.anim(), ShellUi.ROW_PAD_DP);
        anim.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                boolean on = anim.isChecked();
                prefs.set(Prefs.ANIM, on);
                Anim.resetCache();
                AppLog.i("anim  界面动画 " + (on ? "开启" : "关闭"));
            }
        });
        addRow(g, anim, true);

        final CheckBox autoExit = ui.checkRow(
                Lang.t("断开连接后 5 秒自动退出", "Exit 5 seconds after the link drops"),
                prefs.autoExit(), ShellUi.ROW_PAD_DP);
        autoExit.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                boolean on = autoExit.isChecked();
                prefs.set(Prefs.AUTO_EXIT, on);
                AppLog.i("auto  断开后自动退出 " + (on ? "开启" : "关闭"));
            }
        });
        addRow(g, autoExit, true);

        String[] gearNames = {
                Lang.t("小", "Small"), Lang.t("中", "Medium"),
                Lang.t("大", "Large"), Lang.t("特大", "Extra large")};
        int gearAt = Math.max(0, Math.min(gearNames.length - 1, prefs.gearSize()));
        ShellUi.Pick gearPick = new ShellUi.Pick() {
            @Override public void onPick(int index) {
                prefs.setGearSize(index);
                AppLog.i("ui    按钮大小 -> " + index);
            }
        };
        View gearRadios = compact ? ui.radioColumn(gearNames, gearAt, gearPick)
                : ui.radioRow(gearNames, gearAt, gearPick);
        addRow(g, rowWithLabel(Lang.t("设置按钮大小", "Settings button size"), gearRadios), true);

        addRow(g, ui.valueRow(Lang.t("把按钮放回右上角", "Reset button position"),
                "", new View.OnClickListener() {
                    @Override public void onClick(View v) {
                        prefs.setGear(1f, 0f);
                        AppLog.i("ui    按钮位置复位");
                        ui.toast(Lang.t("已放回右上角", "Moved back to the top-right"));
                    }
                }), false);
    }

    // ------------------------------------------------------------------ 状态浮窗

    private void buildHud(LinearLayout page) {
        pageHeader(page, Lang.t("状态浮窗", "Status overlay"),
                Lang.t("选择投屏时左上角浮窗要显示的读数，修改立即生效。",
                        "Choose the read-outs shown by the overlay while casting; changes apply immediately."));
        LinearLayout g = ui.card();
        LinearLayout.LayoutParams glp = rowLp();
        glp.topMargin = ui.dp(16);
        page.addView(g, glp);

        hudMaster = ui.checkRow(Lang.t("显示状态浮窗", "Show status overlay"),
                prefs.showHud(), ShellUi.ROW_PAD_DP);
        hudMaster.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                boolean on = hudMaster.isChecked();
                prefs.set(Prefs.SHOW_HUD, on);
                AppLog.i("hud   状态浮窗 -> " + on);
                applyHudEnabled(on);
                refreshHudPreview();
            }
        });
        addRow(g, hudMaster, true);

        String[] names = {
                Lang.t("分辨率与帧率", "Resolution & frame rate"),
                Lang.t("码率", "Bitrate"),
                Lang.t("延迟", "Latency"),
                Lang.t("编码信息", "Encoder info")};
        boolean[] items = prefs.hudItems();
        for (int i = 0; i < Prefs.HUD_ITEMS; i++) {
            final int index = i;
            CheckBox cb = ui.checkRow(names[i], items[i], ShellUi.ROW_PAD_DP + 14);
            cb.setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View v) {
                    boolean on = hudChecks[index].isChecked();
                    prefs.setHudItem(index, on);
                    AppLog.i("hud   显示项 " + index + " -> " + on);
                    refreshHudPreview();
                }
            });
            hudChecks[i] = cb;
            addRow(g, cb, i < Prefs.HUD_ITEMS - 1);
        }
        addHint(g, Lang.t("取消勾选的项目不会在状态浮窗里显示；投屏时立即生效。",
                "Unticked items are left out of the status overlay; changes apply while casting."), 10);
        applyHudEnabled(prefs.showHud());

        // ---- live preview: the real overlay's format, fed by the same Live data
        LinearLayout pvCard = group(page, Lang.t("实时预览", "Live preview"));
        LinearLayout win = new LinearLayout(this);
        win.setOrientation(LinearLayout.VERTICAL);
        win.setGravity(Gravity.CENTER_VERTICAL);
        win.setMinimumHeight(ui.dp(84));
        win.setBackground(ui.hudWindow());
        int wp = ui.dp(14);
        win.setPadding(wp, ui.dp(12), wp, ui.dp(12));
        hudPreview = ui.text("", 12.5f, ShellUi.HUD_FG, false);
        win.addView(hudPreview, rowLp());
        LinearLayout.LayoutParams wlp = rowLp();
        wlp.topMargin = ui.dp(10);
        wlp.leftMargin = ui.dp(ShellUi.ROW_PAD_DP);
        wlp.rightMargin = ui.dp(ShellUi.ROW_PAD_DP);
        pvCard.addView(win, wlp);

        hudSampleNote = ui.footnote(Lang.t("未在投屏，显示的是示例数据", "Not casting — showing sample data"));
        hudSampleNote.setPadding(ui.dp(ShellUi.ROW_PAD_DP), ui.dp(8), ui.dp(ShellUi.ROW_PAD_DP), 0);
        hudSampleNote.setVisibility(View.GONE);
        pvCard.addView(hudSampleNote, rowLp());

        addHint(pvCard, Lang.t("预览与投屏时的状态浮窗使用同一套格式；投屏中会跟随真实读数实时刷新。",
                "The preview uses the same format as the real overlay and follows the live read-out while casting."), 10);

        refreshHudPreview();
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

    /** Copy the stored HUD switches back into the controls (no callbacks fire). */
    private void syncHudControls() {
        boolean on = prefs.showHud();
        boolean[] items = prefs.hudItems();
        if (hudMaster != null) {
            hudMaster.setChecked(on);
        }
        for (int i = 0; i < Prefs.HUD_ITEMS; i++) {
            if (hudChecks[i] != null && i < items.length) {
                hudChecks[i].setChecked(items[i]);
            }
        }
        applyHudEnabled(on);
    }

    /**
     * One pass over the preview.  Live data comes from the very same place the
     * real HUD reads: {@code Live.stats} (a defensive copy), {@code Live.streaming}
     * and {@code Live.note}; formatting goes through {@link ShellUi#hudSnapshot},
     * the formatter the cast sheet uses.  Only while nothing is cast does the
     * preview show a sample, and the footnote under it says so.
     */
    private void refreshHudPreview() {
        if (hudPreview == null) {
            return;
        }
        boolean show = prefs.showHud();
        boolean[] items = prefs.hudItems();
        boolean any = ShellUi.anyHudItem(items);
        boolean streaming = Live.streaming;
        Stats raw = Live.stats;
        Stats live = raw == null ? null : raw.copy();
        boolean hasLive = streaming && live != null;
        boolean sample = !streaming && show && any;
        Stats s = hasLive ? live : (sample ? HUD_SAMPLE : null);
        String note = hasLive ? (Live.note == null ? "" : Live.note) : (sample ? HUD_SAMPLE_NOTE : "");

        StringBuilder sig = new StringBuilder();
        sig.append(show ? '1' : '0').append('|');
        for (int i = 0; i < Prefs.HUD_ITEMS; i++) {
            sig.append(i < items.length && items[i] ? '1' : '0');
        }
        sig.append('|').append(hasLive ? '1' : '0').append('|').append(sample ? '1' : '0')
                .append('|').append(note);
        if (s != null) {
            sig.append('|').append(s.width).append(',').append(s.height).append(',')
                    .append(s.fps).append(',').append(s.streamFps).append(',')
                    .append(s.shownFps).append(',').append(s.screenHz).append(',')
                    .append(s.mbps).append(',').append(s.latencyMs);
        }
        String sigText = sig.toString();
        if (!sigText.equals(hudSig)) {
            hudSig = sigText;
            ui.hudSnapshot(hudPreview, show, items, hasLive || sample, s, note, 12.5f, 11f);
        }
        if (hudSampleNote != null) {
            hudSampleNote.setVisibility(sample ? View.VISIBLE : View.GONE);
        }
    }

    // ------------------------------------------------------------------ 触摸

    private void buildTouch(LinearLayout page) {
        pageHeader(page, Lang.t("触摸", "Touch"),
                Lang.t("手势说明与可选的触摸认证。", "Gesture reference and optional touch authentication."));
        LinearLayout g = ui.card();
        LinearLayout.LayoutParams glp = rowLp();
        glp.topMargin = ui.dp(16);
        page.addView(g, glp);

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

    private void buildLog(LinearLayout page) {
        pageHeader(page, Lang.t("后台与日志", "Background & logs"),
                Lang.t("保持后台连接与诊断日志。", "Keeping the link alive in the background, and diagnostic logs."));
        LinearLayout g = ui.card();
        LinearLayout.LayoutParams glp = rowLp();
        glp.topMargin = ui.dp(16);
        page.addView(g, glp);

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

        final CheckBox logCheck = ui.checkRow(Lang.t("把日志写到文件", "Write logs to a file"),
                prefs.logging(), ShellUi.ROW_PAD_DP);
        logCheck.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                boolean on = logCheck.isChecked();
                prefs.set(Prefs.LOGGING, on);
                AppLog.setEnabled(on);
                AppLog.i("log   日志文件 " + (on ? "开启" : "关闭"));
                logBox.setVisibility(on ? View.VISIBLE : View.GONE);
                refreshLogPath();
            }
        });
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

    private void buildAbout(LinearLayout page) {
        aboutMain = new LinearLayout(this);
        aboutMain.setOrientation(LinearLayout.VERTICAL);
        page.addView(aboutMain, rowLp());

        pageHeader(aboutMain, Lang.t("关于", "About"),
                Lang.t("版本信息、应用内更新与开源致谢。", "Version, in-app updates and credits."));

        // The whole update section (installed version, check button, status,
        // download progress, install action and release notes) comes from
        // UpdatePane and lives right here in the page -- no separate screen.
        updatePane = new UpdatePane(this);
        View updateView = updatePane.view();
        LinearLayout.LayoutParams ulp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        ulp.topMargin = ui.dp(16);
        aboutMain.addView(updateView, ulp);

        LinearLayout card = ui.card();
        LinearLayout.LayoutParams clp = rowLp();
        clp.topMargin = ui.dp(16);
        aboutMain.addView(card, clp);

        final CheckBox autoCheck = ui.checkRow(
                Lang.t("自动检查更新", "Check for updates automatically"),
                prefs.autoCheckUpdate(), ShellUi.ROW_PAD_DP);
        autoCheck.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                boolean on = autoCheck.isChecked();
                prefs.setAutoCheckUpdate(on);
                AppLog.i("update 自动检查更新 -> " + on);
            }
        });
        addRow(card, autoCheck, false);
        addHint(card, Lang.t(
                "打开应用或连接电脑时在后台检查新版本；发现新版本会先询问是否更新，不会自动下载或安装。",
                "Checks for a new version in the background when the app starts or connects to the PC. "
                        + "When one is found you are asked first -- nothing is downloaded or installed automatically."), 8);
        addDivider(card);
        addRow(card, ui.valueRow(Lang.t("开源许可与致谢", "Licences & thanks"), Lang.t("查看", "View"),
                new View.OnClickListener() {
                    @Override public void onClick(View v) {
                        showLicences(true);
                    }
                }), false);

        TextView footer = ui.footnote("DroidExtend · v" + versionName() + "\n"
                + Lang.t("设置与配对记录保存在本机，重新打开应用后仍然生效。",
                "Settings and paired PCs are stored on this device and persist across launches."));
        footer.setPadding(ui.dp(2), ui.dp(18), ui.dp(2), ui.dp(6));
        aboutMain.addView(footer, rowLp());

        // ---- credits: a subpage of 关于 shown in this same right-hand pane ----
        aboutLicences = new LinearLayout(this);
        aboutLicences.setOrientation(LinearLayout.VERTICAL);
        aboutLicences.setVisibility(View.GONE);
        page.addView(aboutLicences, rowLp());

        Button backLink = ui.textButton("‹ " + Lang.t("返回关于", "Back to About"));
        backLink.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                showLicences(false);
            }
        });
        aboutLicences.addView(backLink, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView ltitle = ui.text(Lang.t("开源许可与致谢", "Licences & thanks"), 18f, ShellUi.TEXT, true);
        LinearLayout.LayoutParams ltlp = rowLp();
        ltlp.topMargin = ui.dp(2);
        aboutLicences.addView(ltitle, ltlp);

        LinearLayout lcard = ui.card();
        LinearLayout.LayoutParams lclp = rowLp();
        lclp.topMargin = ui.dp(16);
        aboutLicences.addView(lcard, lclp);
        addParagraph(lcard, Lang.t("界面与实现", "Interface & implementation"),
                Lang.t("DroidExtend 安卓端的界面与功能由项目自行实现，使用 Android 平台自带的组件，未打包第三方界面或网络库。",
                        "The Android interface and features of DroidExtend are implemented by the project itself, "
                                + "using components that ship with the Android platform. No third-party UI or "
                                + "networking libraries are bundled."), true);
        addDivider(lcard);
        addParagraph(lcard, Lang.t("致谢", "Thanks"),
                Lang.t("感谢所有使用、反馈并帮助改进 DroidExtend 的人。",
                        "Thanks to everyone who uses DroidExtend, reports problems and helps improve it."), false);
    }

    private void addParagraph(LinearLayout card, String heading, String body, boolean dividerAfter) {
        int p = ui.dp(ShellUi.ROW_PAD_DP);
        TextView h = ui.text(heading, 12.5f, ShellUi.DIM, true);
        h.setPadding(p, ui.dp(12), p, ui.dp(3));
        card.addView(h, rowLp());
        TextView b = ui.text(body, 13.5f, ShellUi.TEXT, false);
        b.setLineSpacing(0f, 1.4f);
        b.setPadding(p, 0, p, ui.dp(14));
        card.addView(b, rowLp());
        if (dividerAfter) {
            addDivider(card);
        }
    }

    /** Show or hide the credits subpage inside 关于 (never a dialog, never a new page). */
    private void showLicences(boolean show) {
        if (aboutMain == null || aboutLicences == null || licencesShown == show) {
            return;
        }
        licencesShown = show;
        applyLicences(true);
    }

    private void applyLicences(boolean animate) {
        if (aboutMain == null || aboutLicences == null) {
            return;
        }
        aboutMain.setVisibility(licencesShown ? View.GONE : View.VISIBLE);
        aboutLicences.setVisibility(licencesShown ? View.VISIBLE : View.GONE);
        if (scroll != null) {
            scroll.scrollTo(0, 0);
        }
        View shown = licencesShown ? aboutLicences : aboutMain;
        shown.animate().cancel();
        if (animate && Anim.allowed(this, prefs)) {
            shown.setAlpha(0f);
            shown.animate().alpha(1f).setDuration(Anim.ms(this, 140)).start();
        } else {
            shown.setAlpha(1f);
        }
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
