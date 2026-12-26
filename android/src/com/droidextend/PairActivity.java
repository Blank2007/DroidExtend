package com.droidextend;

import android.app.Activity;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.Locale;

/**
 * The phone half of PC-initiated pairing: the PC asks to pair, this dialog
 * shows the six-digit code for the user to type on the PC, and it goes away
 * by itself as soon as the code was used, expired or was cancelled.
 *
 * <p>It is a translucent, full-screen overlay ({@code Theme.DroidExtend.Panel}):
 * the cast view underneath keeps running, dimmed by a dark scrim.  A tap on
 * the scrim does nothing on purpose -- the code must survive a stray finger
 * while the user is typing it on the PC.  Only 取消 / Back cancel the request.
 *
 * <p>Every value comes from {@link LanClient}: {@code pairingActive()},
 * {@code pairingCode()} ("482 913"), {@code pairingRemainingSeconds()},
 * {@code pairingPcName()} and {@code lastPairOutcome()} ("ok:&lt;name&gt;" or
 * "code" / "expired" / "locked" / "busy").  There is no text field here: the
 * code is typed on the computer.
 */
public class PairActivity extends Activity {

    /** Card width on a wide screen, in dp; narrower screens shrink it to fit. */
    private static final int CARD_DP = 380;
    /** Gap kept on each side of the card, in dp. */
    private static final int CARD_MARGIN_DP = 24;
    private static final long TICK_MS = 500L;
    /** How long the "paired" confirmation stays up before the dialog closes. */
    private static final long SUCCESS_LINGER_MS = 800L;
    /** Dark wash over the cast screen: visible underneath, clearly out of focus. */
    private static final int SCRIM = 0xCC000000;

    private Prefs prefs;
    private ShellUi ui;
    private LanClient lan;

    private FrameLayout root;
    private LinearLayout card;
    private TextView topLabel;
    private TextView titleView;
    private TextView descView;
    private LinearLayout codePlate;
    private TextView codeView;
    private TextView countdownView;
    private Button cancelButton;

    /** True once the dialog was built for a live pairing window. */
    private boolean activeUi;
    /** True once success is showing or the dialog is already on its way out. */
    private boolean ending;
    private String shownPc = "";
    private String shownCode = "";

    private final Handler handler = new Handler(Looper.getMainLooper());

    private final Runnable tick = new Runnable() {
        @Override public void run() {
            if (ending || !activeUi) {
                return;
            }
            refresh();
            if (!ending) {
                handler.postDelayed(this, TICK_MS);
            }
        }
    };

    private final Runnable closeAfterSuccess = new Runnable() {
        @Override public void run() {
            if (!isFinishing()) {
                finish();
            }
        }
    };

    private final LanClient.Listener lanListener = new LanClient.Listener() {
        @Override public void onLanChanged() {
            if (ending || !activeUi) {
                return;
            }
            refresh();
        }
    };

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        prefs = new Prefs(this);
        Lang.set(Lang.resolve(prefs.lang(), getResources().getConfiguration().locale));
        ui = new ShellUi(this);
        lan = LanClient.get(this);
        hideSystemUi();
        if (!pairingLive()) {
            // Started with no pairing window open (a stale launch, or the PC
            // already gave up): there is no code to show.
            finish();
            return;
        }
        root = build();
        setContentView(root);
        activeUi = true;
        if (saved == null) {
            Anim.in(card, this, prefs);
        }
        refresh();
    }

    @Override protected void onResume() {
        super.onResume();
        if (!activeUi) {
            return;
        }
        lan.addListener(lanListener);
        handler.removeCallbacks(tick);
        handler.removeCallbacks(closeAfterSuccess);
        if (ending) {
            // Came back while the success message was showing.
            handler.postDelayed(closeAfterSuccess, SUCCESS_LINGER_MS);
            return;
        }
        refresh();
        if (!ending) {
            handler.postDelayed(tick, TICK_MS);
        }
    }

    @Override protected void onPause() {
        handler.removeCallbacks(tick);
        handler.removeCallbacks(closeAfterSuccess);
        if (activeUi && lan != null) {
            lan.removeListener(lanListener);
        }
        super.onPause();
    }

    @Override protected void onDestroy() {
        handler.removeCallbacksAndMessages(null);
        if (lan != null) {
            lan.removeListener(lanListener);
        }
        super.onDestroy();
    }

    /**
     * singleTop: a second launch while this dialog is still up lands here.
     * If the previous session's success note was lingering, revive the card
     * for the new request instead of letting the old timer close it.
     */
    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        if (!activeUi) {
            return;
        }
        if (ending) {
            ending = false;
            handler.removeCallbacks(closeAfterSuccess);
            handler.removeCallbacks(tick);
            descView.setVisibility(View.VISIBLE);
            codePlate.setVisibility(View.VISIBLE);
            countdownView.setVisibility(View.VISIBLE);
            topLabel.setText(Lang.t("配对请求", "Pairing request"));
            titleView.setTextColor(ShellUi.TEXT);
            cancelButton.setText(Lang.t("取消", "Cancel"));
            shownPc = "";
            shownCode = "";
        }
        refresh();
        handler.removeCallbacks(tick);
        if (!ending) {
            handler.postDelayed(tick, TICK_MS);
        }
    }

    /** Back is the second way to cancel the request; the scrim is not. */
    @Override public void onBackPressed() {
        if (ending) {
            finish();
            return;
        }
        cancelAndFinish();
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
        if (card != null) {
            ViewGroup.LayoutParams lp = card.getLayoutParams();
            int w = cardWidth();
            if (lp.width != w) {
                lp.width = w;
                card.setLayoutParams(lp);
            }
        }
    }

    /** Edge-to-edge, exactly like the cast screen and the settings sheet. */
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

    // ------------------------------------------------------------------ layout

    private static LinearLayout.LayoutParams matchWrap() {
        return new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    private int cardWidth() {
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int fit = screenW - ui.dp(CARD_MARGIN_DP) * 2;
        return Math.max(ui.dp(240), Math.min(ui.dp(CARD_DP), fit));
    }

    private FrameLayout build() {
        FrameLayout rootView = new FrameLayout(this);
        rootView.setBackgroundColor(SCRIM);
        // No click listener on the scrim: tapping outside the card must not
        // cancel the request by accident.

        int width = cardWidth();
        card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setGravity(Gravity.CENTER_HORIZONTAL);
        card.setBackground(ui.round(ShellUi.SURFACE, 18f, ShellUi.LINE2, 1f));
        card.setClipToOutline(true);
        card.setClickable(true);
        int padH = ui.dp(24);
        card.setPadding(padH, ui.dp(22), padH, ui.dp(20));
        card.setElevation(ui.dp(10));

        topLabel = ui.text(Lang.t("配对请求", "Pairing request"), 11.5f, ShellUi.ACCENT, true);
        topLabel.setLetterSpacing(0.08f);
        topLabel.setGravity(Gravity.CENTER);
        card.addView(topLabel, matchWrap());

        titleView = ui.text("", 19f, ShellUi.TEXT, true);
        titleView.setGravity(Gravity.CENTER);
        titleView.setLineSpacing(0, 1.15f);
        LinearLayout.LayoutParams tlp = matchWrap();
        tlp.topMargin = ui.dp(8);
        card.addView(titleView, tlp);

        descView = ui.text(Lang.t("在电脑上输入下面的 6 位配对码", "Enter this 6-digit code on the PC"),
                13f, ShellUi.DIM, false);
        descView.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams dlp = matchWrap();
        dlp.topMargin = ui.dp(6);
        card.addView(descView, dlp);

        codePlate = new LinearLayout(this);
        codePlate.setOrientation(LinearLayout.VERTICAL);
        codePlate.setGravity(Gravity.CENTER_HORIZONTAL);
        codePlate.setBackground(ui.round(ShellUi.FIELD, 12f, ShellUi.LINE, 1f));
        codePlate.setPadding(ui.dp(14), ui.dp(13), ui.dp(14), ui.dp(15));
        codeView = ui.text("— — —", width < ui.dp(310) ? 34f : 44f, ShellUi.ACCENT, true);
        codeView.setTypeface(Typeface.create("monospace", Typeface.BOLD));
        codeView.setLetterSpacing(0.10f);
        codeView.setGravity(Gravity.CENTER);
        codeView.setIncludeFontPadding(false);
        codeView.setSingleLine(true);
        codePlate.addView(codeView, matchWrap());
        LinearLayout.LayoutParams plp = matchWrap();
        plp.topMargin = ui.dp(16);
        card.addView(codePlate, plp);

        countdownView = ui.text("", 12.5f, ShellUi.DIM, false);
        countdownView.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams clp = matchWrap();
        clp.topMargin = ui.dp(12);
        card.addView(countdownView, clp);

        TextView footnote = ui.text(Lang.t("配对成功后，电脑会询问是否信任这台手机。",
                        "After pairing, the PC will ask whether to trust this phone."),
                11.5f, ShellUi.FAINT, false);
        footnote.setGravity(Gravity.CENTER);
        footnote.setLineSpacing(0, 1.3f);
        LinearLayout.LayoutParams flp = matchWrap();
        flp.topMargin = ui.dp(10);
        card.addView(footnote, flp);

        cancelButton = ui.primaryButton(Lang.t("取消", "Cancel"));
        cancelButton.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                if (ending) {
                    finish();
                    return;
                }
                cancelAndFinish();
            }
        });
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        blp.topMargin = ui.dp(18);
        card.addView(cancelButton, blp);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                width, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        rootView.addView(card, lp);
        return rootView;
    }

    // ------------------------------------------------------------------ state

    private boolean pairingLive() {
        try {
            return lan.pairingActive();
        } catch (Throwable t) {
            AppLog.w("ui    读取配对状态失败", t);
            return false;
        }
    }

    /** Redraw code, PC name and countdown from the live pairing session. */
    private void refresh() {
        if (ending || !activeUi) {
            return;
        }
        if (!pairingLive()) {
            onSessionEnded();
            return;
        }

        String pc = "";
        try {
            pc = lan.pairingPcName();
        } catch (Throwable ignored) {
            // Older service build without the accessor: fall back to the
            // neutral name rather than showing an empty title.
        }
        if (pc == null) {
            pc = "";
        }
        pc = pc.trim();
        String display = pc.isEmpty() ? Lang.t("这台电脑", "This PC") : pc;
        if (!display.equals(shownPc)) {
            shownPc = display;
            titleView.setText(Lang.t(display + " 请求配对", display + " wants to pair"));
        }

        String code = "";
        try {
            code = lan.pairingCode();
        } catch (Throwable ignored) {
        }
        if (code == null || code.trim().isEmpty()) {
            code = "— — —";
        }
        if (!code.equals(shownCode)) {
            shownCode = code;
            codeView.setText(code);
        }

        int sec = 0;
        try {
            sec = Math.max(0, lan.pairingRemainingSeconds());
        } catch (Throwable ignored) {
        }
        countdownView.setText(String.format(Locale.US, Lang.t("剩余 %d 秒", "%d s left"), sec));
        countdownView.setTextColor(sec <= 20 ? ShellUi.HUD_WARN : ShellUi.DIM);
    }

    /** The pairing window closed: success lingers briefly, everything else just leaves. */
    private void onSessionEnded() {
        if (ending) {
            return;
        }
        String outcome = "";
        try {
            outcome = lan.lastPairOutcome();
        } catch (Throwable ignored) {
        }
        if (outcome == null) {
            outcome = "";
        }
        if (outcome.startsWith("ok:")) {
            String name = outcome.substring(3).trim();
            if (name.isEmpty()) {
                name = shownPc.isEmpty() ? Lang.t("这台电脑", "This PC") : shownPc;
            }
            showSuccess(name);
            return;
        }
        ending = true;
        handler.removeCallbacks(tick);
        AppLog.i("lan   配对窗口结束 outcome=" + outcome);
        if ("expired".equals(outcome)) {
            ui.toast(Lang.t("配对码已过期", "The pairing code expired"));
        }
        finish();
    }

    private void showSuccess(String name) {
        ending = true;
        handler.removeCallbacks(tick);
        String msg = Lang.t("已与 " + name + " 配对成功", "Paired with " + name);
        topLabel.setText(Lang.t("配对成功", "Paired"));
        titleView.setText(msg);
        titleView.setTextColor(ShellUi.ACCENT);
        descView.setVisibility(View.GONE);
        codePlate.setVisibility(View.GONE);
        countdownView.setVisibility(View.GONE);
        cancelButton.setText(Lang.t("完成", "Done"));
        ui.toast(msg);
        AppLog.i("lan   " + msg);
        handler.removeCallbacks(closeAfterSuccess);
        handler.postDelayed(closeAfterSuccess, SUCCESS_LINGER_MS);
    }

    /** 取消 / Back: burn the code on the phone and leave at once. */
    private void cancelAndFinish() {
        if (ending) {
            finish();
            return;
        }
        ending = true;
        handler.removeCallbacks(tick);
        handler.removeCallbacks(closeAfterSuccess);
        try {
            lan.cancelPairing();
            AppLog.i("lan   用户取消了电脑发起的配对");
        } catch (Throwable t) {
            AppLog.w("ui    取消配对失败", t);
        }
        finish();
    }
}
