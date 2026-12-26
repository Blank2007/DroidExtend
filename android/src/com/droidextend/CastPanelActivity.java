package com.droidextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.DialogInterface;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputFilter;
import android.text.InputType;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.AccelerateInterpolator;
import android.view.animation.DecelerateInterpolator;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.RadioButton;
import android.widget.RadioGroup;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.List;

/**
 * The cast settings panel, drawn as a translucent charcoal sheet over the cast
 * view.  It is the one place where the link is chosen and where the paired
 * PCs are managed:
 *
 * <ul>
 *   <li>a two-way switch, 有线 / 无线 (USB / Wireless), writes
 *       {@link Prefs#setLinkMode(String)}; MainActivity rebuilds its session
 *       when the mode it is running differs from the stored one;</li>
 *   <li>with 无线 selected the same sheet shows the paired PCs (connect,
 *       disconnect, forget), the manual address list, the UDP listener state
 *       and the last pairing outcome.  Pairing itself is started on the PC:
 *       the phone shows the code in {@link PairActivity}, so this sheet has
 *       no code generator and no nearby-PC list;</li>
 *   <li>only the everyday picture switches stay here: the status overlay
 *       master switch, fill-to-screen and the screen direction.  The detailed
 *       overlay items, button size, touch and logs live in
 *       {@link SettingsActivity}, reached through the small 更多设置 link.</li>
 * </ul>
 *
 * <p>Every value shown comes from {@link Live}, {@link Prefs} or
 * {@link LanClient}; before the first statistics report the top read-out is a
 * dash skeleton instead of sample numbers.
 */
public final class CastPanelActivity extends Activity {

    private static final int PANEL_DP = 380;
    /** Upper bound for the scrolling wireless block, in dp. */
    private static final int WIRELESS_MAX_DP = 300;
    private static final int BADGE_ON_BG = 0x263FD1A5;
    private static final int BADGE_DIM_BG = 0x1AFFFFFF;
    private static final String[] DIR_VALUES = {
            Prefs.ORIENT_AUTO, Prefs.ORIENT_LANDSCAPE, Prefs.ORIENT_PORTRAIT};

    private Prefs prefs;
    private ShellUi ui;
    private LanClient lan;

    private FrameLayout root;
    private LinearLayout panel;
    private LinearLayout leftCol;
    private LinearLayout statusCard;
    private TextView chip;
    private TextView hudTop;
    private TextView hudTopNote;
    private TextView stateTitle;
    private TextView statusSub;
    private TextView linkTag;
    private TextView centerTitle;
    private TextView centerSub;
    private GradientDrawable statusDotBg;
    private CheckBox hudCheck;
    private CheckBox fillCheck;
    private RadioGroup dirGroup;

    // Link choice and the wireless block that hangs off it.
    private ShellUi.Segmented linkSeg;
    private TextView wiredNote;
    private ScrollView wirelessScroll;
    private LinearLayout pairedBox;
    private LinearLayout manualListBox;
    private EditText manualInput;
    private TextView lanStatusLine;
    private TextView pairOutcome;

    private boolean panelOpen = true;
    private boolean syncing;
    private String lastHudSig = "";
    private String lastStatusSig = "";
    private String lastModeKey = "";
    private String pairedSig = "";
    private String manualSig = "";
    private String lanSig = "";
    private String outcomeShown = "";

    private final Handler ticker = new Handler(Looper.getMainLooper());
    private final Runnable tick = new Runnable() {
        @Override public void run() {
            refreshLive();
            refreshWireless(false);
            ticker.postDelayed(this, 500);
        }
    };
    private final LanClient.Listener lanListener = new LanClient.Listener() {
        @Override public void onLanChanged() {
            refreshLive();
            refreshWireless(false);
        }
    };

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        prefs = new Prefs(this);
        ui = new ShellUi(this);
        lan = LanClient.get(this);
        hideSystemUi();
        root = build();
        setContentView(root);
        if (saved == null) {
            Anim.in(root, this, prefs);
        }
    }

    @Override protected void onResume() {
        super.onResume();
        lan.addListener(lanListener);
        syncControls();
        ticker.removeCallbacks(tick);
        ticker.post(tick);
    }

    @Override protected void onPause() {
        ticker.removeCallbacks(tick);
        lan.removeListener(lanListener);
        super.onPause();
    }

    @Override protected void onDestroy() {
        ticker.removeCallbacksAndMessages(null);
        if (lan != null) {
            lan.removeListener(lanListener);
        }
        super.onDestroy();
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

    /** Edge-to-edge, exactly like the real cast screen (MainActivity). */
    @SuppressWarnings("deprecation")
    private void hideSystemUi() {
        getWindow().getDecorView().setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
    }

    private static LinearLayout.LayoutParams matchWrap() {
        return new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    // ------------------------------------------------------------------ layout

    private FrameLayout build() {
        final FrameLayout rootView = new FrameLayout(this);
        // Translucent overlay (Theme.DroidExtend.Panel, values-v27): the live
        // cast view stays right behind this window and keeps decoding.  Only a
        // dim scrim is drawn outside the popover; a tap there closes the sheet.
        rootView.setBackgroundColor(0x73000000);
        rootView.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                setPanelOpen(false);
            }
        });

        // Real session state in the middle of the wash: the page no longer
        // pretends a video is playing here, it only says what the link is doing.
        LinearLayout mid = new LinearLayout(this);
        mid.setOrientation(LinearLayout.VERTICAL);
        mid.setGravity(Gravity.CENTER_HORIZONTAL);
        // The video is visible through the overlay, so the placeholder copy
        // that used to sit in the middle of an empty page has no place here.
        mid.setVisibility(View.GONE);
        centerTitle = ui.text("", 17f, ShellUi.DIM, true);
        centerTitle.setGravity(Gravity.CENTER);
        mid.addView(centerTitle);
        centerSub = ui.text("", 12f, ShellUi.FAINT, false);
        centerSub.setGravity(Gravity.CENTER);
        centerSub.setPadding(0, ui.dp(5), 0, 0);
        mid.addView(centerSub);
        FrameLayout.LayoutParams mlp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        mlp.bottomMargin = ui.dp(36);
        rootView.addView(mid, mlp);

        // Top edge: the unlabelled read-out on the left, the round tune button
        // on the right.  Over a live cast view the read-out belongs to the real
        // HUD underneath; opened on its own this page draws the same lines.
        LinearLayout top = new LinearLayout(this);
        top.setOrientation(LinearLayout.HORIZONTAL);
        top.setGravity(Gravity.TOP);
        top.setPadding(ui.dp(20), ui.dp(10), ui.dp(10), 0);
        leftCol = new LinearLayout(this);
        leftCol.setOrientation(LinearLayout.VERTICAL);
        hudTop = ui.text("", 12.5f, ShellUi.HUD_FG, false);
        leftCol.addView(hudTop, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        hudTopNote = ui.footnote(Lang.t("正在等待投屏数据…", "Waiting for cast data…"));
        hudTopNote.setVisibility(View.GONE);
        LinearLayout.LayoutParams tnlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tnlp.topMargin = ui.dp(2);
        leftCol.addView(hudTopNote, tnlp);
        leftCol.setVisibility(View.INVISIBLE);
        top.addView(leftCol, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        ImageButton gear = ui.circleIconButton(R.drawable.ic_settings, ShellUi.TEXT,
                Lang.t("投屏设置", "Cast settings"), 44, 0x990E0F12, 0x3DFFFFFF);
        gear.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                setPanelOpen(!panelOpen);
            }
        });
        top.addView(gear);
        rootView.addView(top, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));

        // ---- the compact popover ------------------------------------------
        panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackground(ui.round(ShellUi.SURFACE, 12f, ShellUi.LINE2));
        panel.setClipToOutline(true);
        panel.setPadding(ui.dp(12), ui.dp(6), ui.dp(12), ui.dp(10));
        panel.setClickable(true);
        panel.setElevation(ui.dp(6));

        LinearLayout head = new LinearLayout(this);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(ui.text(Lang.t("投屏设置", "Cast settings"), 14f, ShellUi.TEXT, true));

        chip = ui.text("", 10.5f, ShellUi.ACCENT, true);
        chip.setBackground(ui.round(0x1F3FD1A5, 9f, 0));
        chip.setPadding(ui.dp(8), ui.dp(2), ui.dp(8), ui.dp(3));
        LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        cl.leftMargin = ui.dp(8);
        head.addView(chip, cl);

        head.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));

        ImageButton close = ui.iconButton(R.drawable.ic_close, ShellUi.DIM,
                Lang.t("关闭", "Close"), 36);
        close.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                setPanelOpen(false);
            }
        });
        head.addView(close);
        panel.addView(head, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        buildStatusCard();
        buildLinkBlock();
        buildQuickBlock();
        buildMoreLink();

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                Math.min(ui.dp(PANEL_DP), getResources().getDisplayMetrics().widthPixels - ui.dp(32)),
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.END);
        lp.rightMargin = ui.dp(16);
        lp.bottomMargin = ui.dp(16);
        rootView.addView(panel, lp);
        return rootView;
    }

    /** Real link state: dot + headline, peer address, and the link flavour. */
    private void buildStatusCard() {
        statusCard = new LinearLayout(this);
        statusCard.setOrientation(LinearLayout.VERTICAL);
        statusCard.setBackground(ui.round(ShellUi.FIELD, 8f, ShellUi.LINE));
        statusCard.setPadding(ui.dp(10), ui.dp(7), ui.dp(10), ui.dp(7));

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        View dot = new View(this);
        statusDotBg = new GradientDrawable();
        statusDotBg.setShape(GradientDrawable.OVAL);
        statusDotBg.setColor(ShellUi.DIM);
        dot.setBackground(statusDotBg);
        row.addView(dot, new LinearLayout.LayoutParams(ui.dp(7), ui.dp(7)));

        stateTitle = ui.text("", 13f, ShellUi.TEXT, true);
        LinearLayout.LayoutParams stl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        stl.leftMargin = ui.dp(7);
        row.addView(stateTitle, stl);
        row.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));

        linkTag = ui.text("", 11f, ShellUi.DIM, false);
        linkTag.setTypeface(Typeface.MONOSPACE);
        row.addView(linkTag);
        statusCard.addView(row, matchWrap());

        statusSub = ui.text("", 11.5f, ShellUi.DIM, false);
        statusSub.setSingleLine(true);
        statusSub.setEllipsize(TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams sl = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        sl.topMargin = ui.dp(3);
        statusCard.addView(statusSub, sl);

        LinearLayout.LayoutParams sclp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        sclp.topMargin = ui.dp(4);
        panel.addView(statusCard, sclp);
    }

    // ------------------------------------------------------------------ link

    /**
     * 连接方式: the USB / Wireless switch.  Wired shows a single footnote;
     * wireless unfolds the paired-PC list and pairing status inside the sheet.
     */
    private void buildLinkBlock() {
        panel.addView(ui.segTitle(Lang.t("连接方式", "Connection")));
        linkSeg = ui.segmented(new String[]{Lang.t("有线", "USB"), Lang.t("无线", "Wireless")},
                Prefs.LINK_WIFI.equals(prefs.linkMode()) ? 1 : 0, new ShellUi.Pick() {
                    @Override public void onPick(int index) {
                        if (syncing) {
                            return;
                        }
                        if (index == 0) {
                            pickWired();
                        } else {
                            pickWireless();
                        }
                    }
                });
        panel.addView(linkSeg.view, matchWrap());

        wiredNote = ui.footnote(Lang.t(
                "用数据线连接电脑，在电脑端点「开始投屏」。",
                "Connect the USB cable, then press Start on the PC."));
        wiredNote.setPadding(ui.dp(2), ui.dp(5), ui.dp(2), ui.dp(2));
        panel.addView(wiredNote, matchWrap());

        buildWirelessBlock();
        panel.addView(wirelessScroll, matchWrap());

        boolean wifi = Prefs.LINK_WIFI.equals(prefs.linkMode());
        wiredNote.setVisibility(wifi ? View.GONE : View.VISIBLE);
        wirelessScroll.setVisibility(wifi ? View.VISIBLE : View.GONE);
    }

    private void pickWired() {
        prefs.setLinkMode(Prefs.LINK_USB);
        AppLog.i("link  连接方式 -> 有线");
        // Any wireless session -- casting, still waiting for the PC, or
        // already dropped -- has to be rebuilt as a USB link, so close the
        // sheet whenever the running session is wireless (not only while
        // frames are flowing).
        boolean wasWirelessSession = Live.wireless && Live.active;
        applyLinkUi();
        refreshLive();
        if (wasWirelessSession) {
            // MainActivity.onResume() sees the stored mode differ from the
            // session it is running and rebuilds it as a USB link.
            finish();
        }
    }

    private void pickWireless() {
        prefs.setLinkMode(Prefs.LINK_WIFI);
        AppLog.i("link  连接方式 -> 无线");
        LanClient.Paired active = null;
        try {
            active = lan.activePairing();
        } catch (Throwable t) {
            AppLog.w("ui    读取已配对电脑失败", t);
        }
        // Already have a PC remembered: closing the sheet lets MainActivity
        // rebuild its session in wireless mode, which connects that PC again.
        // When there is no cast view underneath (panel opened on its own) the
        // sheet simply stays and shows the wireless block.
        if (!Live.wireless && Live.active && active != null && active.isUsable()) {
            finish();
            return;
        }
        applyLinkUi();
        refreshLive();
    }

    private void applyLinkUi() {
        boolean wifi = Prefs.LINK_WIFI.equals(prefs.linkMode());
        linkSeg.setSelected(wifi ? 1 : 0);
        wiredNote.setVisibility(wifi ? View.GONE : View.VISIBLE);
        wirelessScroll.setVisibility(wifi ? View.VISIBLE : View.GONE);
        if (wifi) {
            ensureLanStarted();
            refreshWireless(true);
        }
    }

    private void ensureLanStarted() {
        try {
            if (!lan.isRunning()) {
                lan.start();
            }
        } catch (Throwable t) {
            AppLog.w("ui    启动局域网发现失败", t);
        }
    }

    // ------------------------------------------------------------------ wireless block

    /** A ScrollView that never grows past its cap, so the sheet stays on screen. */
    private static final class MaxScrollView extends ScrollView {
        private int maxHeight = Integer.MAX_VALUE;

        MaxScrollView(Context c) {
            super(c);
        }

        void setMaxHeight(int px) {
            maxHeight = px;
        }

        @Override protected void onMeasure(int widthMeasureSpec, int heightMeasureSpec) {
            int mode = MeasureSpec.getMode(heightMeasureSpec);
            int size = MeasureSpec.getSize(heightMeasureSpec);
            int cap = mode == MeasureSpec.UNSPECIFIED ? maxHeight : Math.min(maxHeight, size);
            super.onMeasure(widthMeasureSpec, MeasureSpec.makeMeasureSpec(cap, MeasureSpec.AT_MOST));
        }
    }

    private void buildWirelessBlock() {
        MaxScrollView sv = new MaxScrollView(this);
        sv.setMaxHeight(ui.dp(WIRELESS_MAX_DP));
        sv.setVerticalScrollBarEnabled(false);
        sv.setFillViewport(false);
        sv.setOverScrollMode(View.OVER_SCROLL_IF_CONTENT_SCROLLS);
        sv.setVisibility(View.GONE);
        wirelessScroll = sv;

        LinearLayout content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);

        content.addView(wirelessTitle(Lang.t("已配对电脑", "Paired PCs"), 2));
        pairedBox = new LinearLayout(this);
        pairedBox.setOrientation(LinearLayout.VERTICAL);
        content.addView(pairedBox, matchWrap());

        // Last pairing result reported by LanClient (empty while there is none).
        pairOutcome = ui.text("", 11.5f, ShellUi.DIM, false);
        pairOutcome.setLineSpacing(0, 1.2f);
        pairOutcome.setPadding(ui.dp(2), ui.dp(5), ui.dp(2), 0);
        pairOutcome.setVisibility(View.GONE);
        content.addView(pairOutcome, matchWrap());

        content.addView(wirelessTitle(Lang.t("手动添加电脑地址", "Add a PC address manually"), 11));
        LinearLayout inputRow = new LinearLayout(this);
        inputRow.setOrientation(LinearLayout.HORIZONTAL);
        inputRow.setGravity(Gravity.CENTER_VERTICAL);
        manualInput = ui.input(Lang.t("电脑 IP 或 IP:端口", "PC IP or IP:port"),
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        manualInput.setFilters(new InputFilter[]{new InputFilter.LengthFilter(64)});
        manualInput.setImeOptions(EditorInfo.IME_ACTION_DONE);
        manualInput.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            @Override public boolean onEditorAction(TextView v, int actionId, KeyEvent event) {
                if (actionId == EditorInfo.IME_ACTION_DONE) {
                    addManual();
                    return true;
                }
                return false;
            }
        });
        inputRow.addView(manualInput, new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        Button add = ui.smallPrimaryButton(Lang.t("添加", "Add"));
        add.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                addManual();
            }
        });
        LinearLayout.LayoutParams alp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        alp.leftMargin = ui.dp(6);
        inputRow.addView(add, alp);
        content.addView(inputRow, matchWrap());

        manualListBox = new LinearLayout(this);
        manualListBox.setOrientation(LinearLayout.VERTICAL);
        content.addView(manualListBox, matchWrap());

        lanStatusLine = ui.text("", 11.5f, ShellUi.DIM, false);
        lanStatusLine.setPadding(ui.dp(2), ui.dp(9), ui.dp(2), ui.dp(1));
        content.addView(lanStatusLine, matchWrap());

        sv.addView(content, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
    }

    private TextView wirelessTitle(String s, int topDp) {
        TextView t = ui.text(s, 11.5f, ShellUi.DIM, true);
        t.setPadding(ui.dp(2), ui.dp(topDp), 0, ui.dp(3));
        return t;
    }

    /**
     * One pass over the wireless state.  Each sub-list has its own signature;
     * a block is rebuilt only when its content really changed, so the 500 ms
     * tick and the discovery callbacks never recreate rows needlessly (and a
     * half-typed manual address keeps its focus and text).
     */
    private void refreshWireless(boolean force) {
        if (wirelessScroll == null || wirelessScroll.getVisibility() != View.VISIBLE) {
            return;
        }
        try {
            String activeId = lan.activePcId();
            boolean casting = Live.streaming && Live.wireless;

            List<LanClient.Paired> paired = lan.paired();
            StringBuilder sb = new StringBuilder();
            sb.append("active=").append(activeId == null ? "-" : activeId)
                    .append("|casting=").append(casting).append(';');
            if (paired != null) {
                for (LanClient.Paired p : paired) {
                    sb.append(p.pcId).append('|').append(p.pcName).append('|').append(p.ip).append('|')
                            .append(p.online).append('|').append(p.connected).append('|')
                            .append(p.isUsable()).append(';');
                }
            }
            String pSig = sb.toString();
            if (force || !pSig.equals(pairedSig)) {
                pairedSig = pSig;
                rebuildPaired(paired, activeId, casting);
            }

            refreshPairOutcome();

            List<LanClient.Manual> manual = lan.manualTargets();
            StringBuilder ms = new StringBuilder();
            if (manual != null) {
                for (LanClient.Manual m : manual) {
                    ms.append(m.host).append(':').append(m.port).append('|').append(m.discovered)
                            .append('|').append(m.name).append('|').append(m.ver).append('|')
                            .append(m.paired).append(';');
                }
            }
            String mSig = ms.toString();
            if (force || !mSig.equals(manualSig)) {
                manualSig = mSig;
                rebuildManual(manual);
            }

            boolean running = lan.isRunning();
            String err = lan.lastError();
            String lSig = running + "|" + (running ? lan.boundPort() : (err == null ? "" : err));
            if (force || !lSig.equals(lanSig)) {
                lanSig = lSig;
                if (running) {
                    lanStatusLine.setText("● " + Lang.t("正在监听 UDP ", "Listening on UDP ")
                            + lan.boundPort());
                    lanStatusLine.setTextColor(ShellUi.HUD_GOOD);
                } else {
                    String msg = err == null || err.isEmpty()
                            ? Lang.t("局域网发现未开启", "LAN discovery is off") : err;
                    lanStatusLine.setText("● " + msg);
                    lanStatusLine.setTextColor(ShellUi.HUD_BAD);
                }
            }
        } catch (Throwable t) {
            // A status read must never take the panel down with it.
            AppLog.w("ui    读取无线状态失败", t);
        }
    }

    private void rebuildPaired(List<LanClient.Paired> paired, String activeId, boolean casting) {
        pairedBox.removeAllViews();
        if (paired == null || paired.isEmpty()) {
            TextView empty = ui.footnote(Lang.t(
                    "还没有配对的电脑。在电脑端发起配对后，这台手机会弹出窗口让你输入配对码。",
                    "No paired PCs yet. Start pairing on the PC; this phone will ask for the code."));
            empty.setPadding(ui.dp(2), ui.dp(2), ui.dp(2), ui.dp(4));
            pairedBox.addView(empty, matchWrap());
            return;
        }
        for (int i = 0; i < paired.size(); i++) {
            final LanClient.Paired p = paired.get(i);
            boolean isActive = activeId != null && activeId.equals(p.pcId);
            boolean isCasting = casting && isActive;

            LinearLayout card = new LinearLayout(this);
            card.setOrientation(LinearLayout.VERTICAL);
            card.setBackground(ui.round(ShellUi.FIELD, 8f, ShellUi.LINE));
            card.setPadding(ui.dp(10), ui.dp(7), ui.dp(10), ui.dp(8));

            LinearLayout top = new LinearLayout(this);
            top.setOrientation(LinearLayout.HORIZONTAL);
            top.setGravity(Gravity.CENTER_VERTICAL);

            LinearLayout names = new LinearLayout(this);
            names.setOrientation(LinearLayout.VERTICAL);
            String name = p.pcName == null ? "" : p.pcName.trim();
            if (name.isEmpty()) {
                name = p.pcId == null || p.pcId.isEmpty() ? "PC" : p.pcId;
            }
            TextView title = ui.text(name, 13f, ShellUi.TEXT, true);
            title.setSingleLine(true);
            title.setEllipsize(TextUtils.TruncateAt.END);
            names.addView(title);
            TextView ip = ui.text(p.ip == null || p.ip.isEmpty() ? "—" : p.ip, 11.5f, ShellUi.DIM, false);
            ip.setSingleLine(true);
            names.addView(ip);
            top.addView(names, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

            String badgeText;
            int badgeFg;
            int badgeBg;
            if (isCasting) {
                badgeText = Lang.t("投屏中", "Casting");
                badgeFg = ShellUi.ACCENT;
                badgeBg = BADGE_ON_BG;
            } else if (p.online) {
                badgeText = Lang.t("在线", "Online");
                badgeFg = ShellUi.TEXT;
                badgeBg = BADGE_DIM_BG;
            } else {
                badgeText = Lang.t("离线", "Offline");
                badgeFg = ShellUi.FAINT;
                badgeBg = 0x149EA1AA;
            }
            top.addView(ui.badge(badgeText, badgeFg, badgeBg));
            card.addView(top, matchWrap());

            LinearLayout actions = new LinearLayout(this);
            actions.setOrientation(LinearLayout.HORIZONTAL);
            actions.setGravity(Gravity.CENTER_VERTICAL);
            if (!isCasting) {
                Button connect = ui.smallPrimaryButton(Lang.t("连接", "Connect"));
                connect.setOnClickListener(new View.OnClickListener() {
                    @Override public void onClick(View v) {
                        connectPaired(p);
                    }
                });
                actions.addView(connect);
            } else {
                Button disconnect = ui.smallButton(Lang.t("断开", "Disconnect"));
                disconnect.setTextColor(ShellUi.HUD_BAD);
                disconnect.setOnClickListener(new View.OnClickListener() {
                    @Override public void onClick(View v) {
                        disconnectPaired(p);
                    }
                });
                actions.addView(disconnect);
            }
            Button forget = ui.smallButton(Lang.t("忘记", "Forget"));
            forget.setTextColor(ShellUi.DIM);
            forget.setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View v) {
                    confirmForget(p);
                }
            });
            LinearLayout.LayoutParams flp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            flp.leftMargin = ui.dp(6);
            actions.addView(forget, flp);
            LinearLayout.LayoutParams alp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            alp.topMargin = ui.dp(7);
            card.addView(actions, alp);

            LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            if (i > 0) {
                clp.topMargin = ui.dp(6);
            }
            pairedBox.addView(card, clp);
        }
    }

    private void refreshPairOutcome() {
        if (pairOutcome == null) {
            return;
        }
        String outcome = lan.lastPairOutcome();
        String msg = "";
        int color = ShellUi.DIM;
        if (outcome != null && !outcome.isEmpty()) {
            if (outcome.startsWith("ok:")) {
                String n = outcome.substring(3).trim();
                if (n.isEmpty()) {
                    n = Lang.t("电脑", "PC");
                }
                msg = Lang.t("已与「" + n + "」配对成功，点「连接」开始投屏。",
                        "Paired with \"" + n + "\". Tap Connect to start casting.");
                color = ShellUi.ACCENT;
            } else if (LanProtocol.REASON_CODE.equals(outcome)) {
                msg = Lang.t("配对码不正确，请重新输入", "Wrong code -- please try again");
                color = ShellUi.ERROR;
            } else if (LanProtocol.REASON_EXPIRED.equals(outcome)) {
                msg = Lang.t("配对码已过期，请在电脑端重新发起配对",
                        "The code expired -- start pairing again on the PC");
                color = ShellUi.HUD_WARN;
            } else if (LanProtocol.REASON_LOCKED.equals(outcome)) {
                msg = Lang.t("连续 5 次错误，本次配对已作废，请在电脑端重新发起配对",
                        "Five wrong attempts -- this pairing is void, start again on the PC");
                color = ShellUi.ERROR;
            } else if (LanProtocol.REASON_BUSY.equals(outcome)) {
                msg = Lang.t("正在处理其他配对请求，请稍后再试",
                        "Another pairing request is being handled -- try again");
                color = ShellUi.HUD_WARN;
            } else {
                msg = Lang.t("配对失败，请在电脑端重新发起配对后重试",
                        "Pairing failed -- start pairing again on the PC");
                color = ShellUi.ERROR;
            }
        }
        if (!msg.equals(outcomeShown)) {
            outcomeShown = msg;
            pairOutcome.setText(msg);
            pairOutcome.setTextColor(color);
            pairOutcome.setVisibility(msg.isEmpty() ? View.GONE : View.VISIBLE);
        }
    }

    private void rebuildManual(List<LanClient.Manual> manual) {
        manualListBox.removeAllViews();
        if (manual == null || manual.isEmpty()) {
            TextView empty = ui.footnote(Lang.t("还没有手动添加的电脑。", "No manually added PCs yet."));
            empty.setPadding(ui.dp(2), ui.dp(5), ui.dp(2), 0);
            manualListBox.addView(empty, matchWrap());
            return;
        }
        for (int i = 0; i < manual.size(); i++) {
            final LanClient.Manual m = manual.get(i);
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(ui.dp(2), ui.dp(4), 0, ui.dp(2));

            LinearLayout texts = new LinearLayout(this);
            texts.setOrientation(LinearLayout.VERTICAL);
            String addr = m.host + ":" + m.port;
            TextView av = ui.text(addr, 12.5f, ShellUi.TEXT, true);
            av.setSingleLine(true);
            av.setEllipsize(TextUtils.TruncateAt.END);
            texts.addView(av);
            String meta;
            if (m.discovered) {
                String nm = m.name == null || m.name.trim().isEmpty() ? m.pcId : m.name.trim();
                meta = nm == null ? "" : nm;
                if (m.ver != null && !m.ver.isEmpty()) {
                    meta += (meta.isEmpty() ? "" : " · ") + Lang.t("版本 ", "v") + m.ver;
                }
                if (meta.isEmpty()) {
                    meta = Lang.t("已发现", "Found");
                }
            } else {
                meta = Lang.t("尚未发现这台电脑", "Not discovered yet");
            }
            TextView mv = ui.text(meta, 11.5f, m.discovered ? ShellUi.DIM : ShellUi.FAINT, false);
            mv.setSingleLine(true);
            mv.setEllipsize(TextUtils.TruncateAt.END);
            texts.addView(mv);
            row.addView(texts, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

            ImageButton remove = ui.iconButton(R.drawable.ic_close, ShellUi.DIM,
                    Lang.t("移除 ", "Remove ") + addr, 34);
            remove.setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View v) {
                    try {
                        if (lan.removeManualTarget(m.host, m.port)) {
                            AppLog.i("lan   移除手动电脑地址 " + m.host + ":" + m.port);
                        }
                    } catch (Throwable t) {
                        AppLog.w("ui    移除手动地址失败", t);
                    }
                    manualSig = "";
                    refreshWireless(false);
                }
            });
            row.addView(remove);
            manualListBox.addView(row, matchWrap());
        }
    }

    private void addManual() {
        if (manualInput == null) {
            return;
        }
        String raw = manualInput.getText().toString().trim();
        if (raw.isEmpty()) {
            ui.toast(Lang.t("请输入电脑的 IP 或 IP:端口", "Enter the PC's IP or IP:port"));
            return;
        }
        boolean ok = false;
        try {
            ok = lan.addManualTarget(raw);
        } catch (Throwable t) {
            AppLog.w("ui    添加手动地址失败", t);
        }
        if (!ok) {
            String err = lan.lastError();
            ui.toast(err != null && !err.isEmpty() ? err
                    : Lang.t("无法添加：请输入正确的 IP 或 IP:端口（端口 1–65535），重复的地址只需添加一次",
                    "Cannot add: enter a valid IP or IP:port (port 1–65535); an existing address only needs adding once"));
            return;
        }
        manualInput.setText("");
        InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
        if (imm != null) {
            imm.hideSoftInputFromWindow(manualInput.getWindowToken(), 0);
        }
        AppLog.i("lan   手动添加电脑地址 " + raw);
        manualSig = "";
        refreshWireless(false);
    }

    private void connectPaired(LanClient.Paired p) {
        if (p == null || !p.isUsable()) {
            ui.toast(Lang.t("配对记录不完整，请「忘记」后重新配对",
                    "Incomplete pairing record -- forget it and pair again"));
            return;
        }
        try {
            lan.connect(p);
            AppLog.i("lan   用户从投屏设置连接 " + p.pcName + " (" + p.pcId + ")");
            // MainActivity.onResume() picks the active pairing up and builds
            // the wireless session.
            finish();
        } catch (Throwable t) {
            AppLog.w("ui    连接已配对电脑失败", t);
            ui.toast(Lang.t("连接失败，请重试", "Could not connect -- try again"));
        }
    }

    /**
     * Same sequence the old wireless page used: stop marking the PC as
     * streaming, close its link, then tell a running MainActivity that the
     * wireless session is over.  The sheet closes; the cast view returns.
     */
    private void disconnectPaired(LanClient.Paired p) {
        String pcId = p.pcId;
        try {
            if (lan.isStreaming(pcId)) {
                lan.setStreaming(pcId, false);
            }
            String active = lan.activePcId();
            if (active != null && active.equals(pcId)) {
                lan.disconnect(pcId);
            }
            Intent stop = new Intent(LanClient.ACTION_DISCONNECT);
            stop.setPackage(getPackageName());
            sendBroadcast(stop);
            AppLog.i("lan   用户在投屏设置面板断开无线连接 " + pcId);
            ui.toast(Lang.t("已断开无线连接", "Wireless disconnected"));
        } catch (Throwable t) {
            AppLog.w("ui    断开无线连接失败", t);
        }
        finish();
    }

    private void confirmForget(final LanClient.Paired p) {
        String name = p.pcName == null || p.pcName.trim().isEmpty() ? p.pcId : p.pcName.trim();
        new AlertDialog.Builder(this)
                .setTitle(Lang.t("忘记这台电脑？", "Forget this PC?"))
                .setMessage("「" + name + "」(" + p.ip + ")\n"
                        + Lang.t("忘记后需要重新配对才能再次无线连接。",
                        "You will need to pair again before connecting wirelessly."))
                .setNegativeButton(Lang.t("取消", "Cancel"), null)
                .setPositiveButton(Lang.t("忘记", "Forget"), new DialogInterface.OnClickListener() {
                    @Override public void onClick(DialogInterface d, int which) {
                        doForget(p);
                    }
                })
                .show();
    }

    private void doForget(LanClient.Paired p) {
        String pcId = p.pcId;
        String name = p.pcName == null || p.pcName.trim().isEmpty() ? p.pcId : p.pcName.trim();
        boolean ok = false;
        try {
            boolean streaming = lan.isStreaming(pcId);
            String active = lan.activePcId();
            boolean isActive = active != null && active.equals(pcId);
            if (streaming) {
                lan.setStreaming(pcId, false);
            }
            if (isActive) {
                lan.disconnect(pcId);
            }
            if (streaming || isActive) {
                Intent stop = new Intent(LanClient.ACTION_DISCONNECT);
                stop.setPackage(getPackageName());
                sendBroadcast(stop);
            }
            ok = lan.forget(pcId);
            AppLog.i("lan   忘记电脑 " + pcId + " -> " + ok);
        } catch (Throwable t) {
            AppLog.w("ui    忘记电脑失败", t);
        }
        ui.toast(ok ? Lang.t("已忘记「" + name + "」", "Forgot \"" + name + "\"")
                : Lang.t("忘记失败，请重试", "Could not forget -- try again"));
        pairedSig = "";
        refreshWireless(true);
        refreshLive();
    }

    // ------------------------------------------------------------------ everyday switches

    /** Only the settings used while casting: overlay master switch, fill, direction. */
    private void buildQuickBlock() {
        panel.addView(ui.segTitle(Lang.t("画面", "Picture")));

        hudCheck = ui.checkRow(Lang.t("显示状态浮窗", "Show status overlay"), prefs.showHud());
        tightCheck(hudCheck);
        hudCheck.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                boolean on = hudCheck.isChecked();
                prefs.set(Prefs.SHOW_HUD, on);
                AppLog.i("hud   状态浮窗 -> " + on);
                refreshLive();
            }
        });
        panel.addView(hudCheck, matchWrap());

        fillCheck = ui.checkRow(
                Lang.t("让画面铺满屏幕（裁掉多余边缘）", "Fill the screen (crop the extra edges)"),
                prefs.fill());
        tightCheck(fillCheck);
        fillCheck.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                prefs.set(Prefs.FILL, fillCheck.isChecked());
                AppLog.i("fill  画面铺满屏幕 " + (fillCheck.isChecked() ? "开启" : "关闭"));
            }
        });
        panel.addView(fillCheck, matchWrap());

        String[] dirNames = {
                Lang.t("跟随平板", "Follow"),
                Lang.t("一直横屏", "Landscape"),
                Lang.t("一直竖屏", "Portrait")};
        dirGroup = (RadioGroup) ui.radioRow(dirNames, indexOf(DIR_VALUES, prefs.orientation()),
                new ShellUi.Pick() {
                    @Override public void onPick(int index) {
                        if (syncing) {
                            return;
                        }
                        prefs.setOrientation(DIR_VALUES[index]);
                        AppLog.i("ui    屏幕方向 -> " + DIR_VALUES[index]);
                    }
                });
        tightenRadios(dirGroup);
        panel.addView(labelledQuick(Lang.t("屏幕方向", "Direction"), dirGroup));
    }

    private LinearLayout labelledQuick(String label, RadioGroup group) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(ui.dp(36));
        TextView l = ui.text(label, 11.5f, ShellUi.DIM, true);
        row.addView(l, new LinearLayout.LayoutParams(ui.dp(62), ViewGroup.LayoutParams.WRAP_CONTENT));
        row.addView(group, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return row;
    }

    /** The quiet way out to the detailed settings: small right-aligned text. */
    private void buildMoreLink() {
        TextView more = ui.text(Lang.t("更多设置 ›", "More settings ›"), 12f, ShellUi.DIM, false);
        more.setGravity(Gravity.END);
        more.setPadding(ui.dp(10), ui.dp(8), ui.dp(4), ui.dp(6));
        more.setBackground(ui.ripple(0, 8f, 0x18FFFFFF));
        more.setClickable(true);
        more.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                startActivity(new Intent(CastPanelActivity.this, SettingsActivity.class));
            }
        });
        LinearLayout.LayoutParams mlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        mlp.topMargin = ui.dp(2);
        panel.addView(more, mlp);
    }

    private void tightCheck(CheckBox cb) {
        cb.setMinHeight(ui.dp(38));
        cb.setMinimumHeight(ui.dp(38));
    }

    private void tightenRadios(RadioGroup group) {
        for (int i = 0; i < group.getChildCount(); i++) {
            View child = group.getChildAt(i);
            if (!(child instanceof RadioButton)) {
                continue;
            }
            RadioButton rb = (RadioButton) child;
            rb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
            rb.setMinHeight(ui.dp(36));
            rb.setMinimumHeight(ui.dp(36));
            ViewGroup.LayoutParams lp = rb.getLayoutParams();
            if (lp instanceof RadioGroup.LayoutParams) {
                ((RadioGroup.LayoutParams) lp).rightMargin = ui.dp(8);
            }
        }
    }

    private static int indexOf(String[] values, String value) {
        for (int i = 0; i < values.length; i++) {
            if (values[i].equals(value)) {
                return i;
            }
        }
        return 0;
    }

    // ------------------------------------------------------------------ motion

    private void setPanelOpen(boolean open) {
        if (panel == null) {
            return;
        }
        if (!open) {
            // Closing the sheet leaves the overlay entirely: the cast view
            // (MainActivity, still streaming underneath) is right behind it.
            finish();
            return;
        }
        panelOpen = open;
        panel.animate().cancel();
        if (!Anim.allowed(this, prefs)) {
            panel.setAlpha(1f);
            panel.setTranslationY(0f);
            return;
        }
        panel.setAlpha(0f);
        panel.setTranslationY(ui.dp(12));
        panel.animate().alpha(1f).translationY(0f)
                .setDuration(Anim.ms(this, 180))
                .setInterpolator(new DecelerateInterpolator()).start();
    }

    // ------------------------------------------------------------------ live data

    /** Copy prefs into the controls after returning from another page. */
    private void syncControls() {
        syncing = true;
        try {
            hudCheck.setChecked(prefs.showHud());
            fillCheck.setChecked(prefs.fill());
            dirGroup.check(dirGroup.getChildAt(indexOf(DIR_VALUES, prefs.orientation())).getId());
            boolean wifi = Prefs.LINK_WIFI.equals(prefs.linkMode());
            linkSeg.setSelected(wifi ? 1 : 0);
            wiredNote.setVisibility(wifi ? View.GONE : View.VISIBLE);
            wirelessScroll.setVisibility(wifi ? View.VISIBLE : View.GONE);
        } finally {
            syncing = false;
        }
        if (wirelessScroll.getVisibility() == View.VISIBLE) {
            ensureLanStarted();
            refreshWireless(true);
        }
        lastHudSig = "";
        lastStatusSig = "";
        refreshLive();
    }

    private String headline() {
        if (Live.streaming) {
            return Lang.t("投屏中", "Casting");
        }
        if (Live.linkLost) {
            return Lang.t("已断开连接", "Disconnected");
        }
        if (!Live.active) {
            return Lang.t("未连接", "Not connected");
        }
        String s = Live.status == null ? "" : Live.status.trim();
        return s.isEmpty() ? Lang.t("未连接", "Not connected") : s;
    }

    private String hudSignature(boolean show, boolean[] items, boolean streaming, Stats s,
                                String note) {
        StringBuilder sb = new StringBuilder();
        sb.append(show ? '1' : '0').append('|');
        for (int i = 0; i < Prefs.HUD_ITEMS; i++) {
            sb.append(items != null && i < items.length && items[i] ? '1' : '0');
        }
        sb.append('|').append(streaming ? '1' : '0').append('|').append(note);
        if (s != null) {
            sb.append('|').append(s.width).append(',').append(s.height).append(',')
                    .append(s.fps).append(',').append(s.streamFps).append(',')
                    .append(s.screenHz).append(',').append(s.shownFps).append(',')
                    .append(s.mbps).append(',').append(s.latencyMs);
        } else {
            sb.append("|null");
        }
        return sb.toString();
    }

    /**
     * One poll of the live snapshot.  Only views whose content actually
     * changed are touched, so a 500 ms tick with unchanged numbers causes no
     * relayout and no visible flicker.
     */
    private void refreshLive() {
        if (root == null) {
            return;
        }
        boolean show = prefs.showHud();
        boolean[] items = prefs.hudItems();
        boolean streaming = Live.streaming;
        Stats raw = Live.stats;
        Stats stats = raw == null ? null : raw.copy();
        String note = Live.note == null ? "" : Live.note;
        boolean any = ShellUi.anyHudItem(items);
        boolean waiting = ShellUi.hudWaiting(show, items, streaming, stats);
        boolean live = streaming && stats != null;
        boolean standalone = !Live.active;

        String hs = hudSignature(show, items, streaming, stats, note) + "|" + standalone;
        if (!hs.equals(lastHudSig)) {
            lastHudSig = hs;
            if (standalone && show) {
                // No cast view underneath (the panel was opened on its own):
                // draw the same read-out here so the top edge still carries it.
                leftCol.setVisibility(View.VISIBLE);
                if (!any) {
                    ui.hudPlaceholder(hudTop, "●", 12.5f);
                    hudTop.setTextColor(live ? ShellUi.HUD_GOOD : ShellUi.FAINT);
                } else {
                    ui.hudSnapshot(hudTop, true, items, streaming, stats, note, 12.5f, 11f);
                }
                hudTopNote.setVisibility(waiting ? View.VISIBLE : View.GONE);
            } else {
                // Over a live cast view the real HUD (HudView in MainActivity)
                // sits right behind this translucent sheet and already draws
                // the read-out.  INVISIBLE (not GONE) keeps the weighted slot
                // so the tune button stays in the top-right corner.
                leftCol.setVisibility(View.INVISIBLE);
            }
        }

        // ---- link status ---------------------------------------------------
        boolean wireless = Live.wireless;
        boolean lost = Live.linkLost;
        // A live stream or a dropped link proves there is a session even if
        // Live.active has not been set yet (e.g. the panel was opened straight
        // from a notification / adb while the service is casting).  Without
        // this the headline said "投屏中" while the chip still said "未连接".
        boolean active = Live.active || streaming || lost;
        String peer = Live.peer == null ? "" : Live.peer.trim();
        String head = headline();
        String sub;
        if (!active) {
            sub = Lang.t("打开投屏界面开始投屏", "Open the cast view to start casting");
        } else if (peer.isEmpty()) {
            sub = Lang.t("正在等待电脑端信息…", "Waiting for the PC…");
        } else if (peer.equalsIgnoreCase("USB")) {
            // MainActivity puts the literal "USB" in Live.peer on the cabled
            // path; the link tag already says USB, so say something useful.
            sub = Lang.t("已通过 USB 数据线连接", "Connected over the USB cable");
        } else if (peer.equalsIgnoreCase("Wi‑Fi") || peer.equalsIgnoreCase("Wi-Fi")) {
            sub = Lang.t("已通过 Wi‑Fi 局域网连接", "Connected over Wi‑Fi");
        } else {
            sub = peer;
        }
        String link = active ? (wireless ? "Wi‑Fi" : "USB") : "—";
        String chipText = active ? (wireless ? "无线 · Wi‑Fi" : "有线 · USB")
                : Lang.t("未连接", "Not connected");
        String modeKey = !active ? "none" : (wireless ? "wifi" : "usb");
        String ss = head + "|" + sub + "|" + link + "|" + chipText + "|" + streaming + "|"
                + lost + "|" + modeKey;
        if (!ss.equals(lastStatusSig)) {
            boolean modeChanged = !lastModeKey.isEmpty() && !lastModeKey.equals(modeKey);
            lastStatusSig = ss;
            lastModeKey = modeKey;

            stateTitle.setText(head);
            stateTitle.setTextColor(streaming || lost ? ShellUi.TEXT : ShellUi.DIM);
            statusDotBg.setColor(streaming ? ShellUi.HUD_GOOD
                    : (lost ? ShellUi.HUD_WARN : ShellUi.DIM));
            statusSub.setText(sub);
            linkTag.setText(link);
            chip.setText(chipText);
            chip.setTextColor(active ? ShellUi.ACCENT : ShellUi.DIM);
            chip.setBackground(ui.round(active ? 0x1F3FD1A5 : 0x14FFFFFF, 9f, 0));
            centerTitle.setText(head);
            centerTitle.setTextColor(streaming ? 0xFFC9CDD5 : ShellUi.DIM);
            centerSub.setText(centerSubText(active, streaming, lost));

            if (modeChanged && Anim.allowed(this, prefs)) {
                // USB <-> Wi-Fi changes what the panel is talking about; a short
                // settle-in says "this is new" without moving anything.
                statusCard.setAlpha(0.45f);
                statusCard.animate().alpha(1f).setDuration(Anim.ms(this, 150))
                        .setInterpolator(new DecelerateInterpolator()).start();
                chip.setAlpha(0.35f);
                chip.animate().alpha(1f).setDuration(Anim.ms(this, 150)).start();
            } else {
                statusCard.setAlpha(1f);
                chip.setAlpha(1f);
            }
        }
    }

    private String centerSubText(boolean active, boolean streaming, boolean lost) {
        if (streaming) {
            return Lang.t("设置会立即生效", "Changes apply immediately");
        }
        if (lost) {
            return Lang.t("回到投屏界面查看连接状态", "Go back to the cast view to check the link");
        }
        if (active) {
            return Lang.t("等待电脑端开始投屏", "Waiting for the PC to start casting");
        }
        return Lang.t("投屏未开始", "Casting has not started");
    }
}
