package com.droidextend;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageInstaller;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.util.Locale;

/**
 * "检查更新" (Check for updates) screen: shows the running version, checks
 * GitHub Releases on demand, shows the newest release's notes, downloads the
 * APK with live progress and hands it to the system installer.
 *
 * Everything here is stock platform UI (no ShellUi dependency) so it can be
 * launched directly with:
 *   adb shell am start -n com.droidextend/.UpdateActivity
 * It needs this manifest entry (merged by the lead):
 *   <activity android:name="com.droidextend.UpdateActivity" android:exported="false"
 *       android:label="@string/app_name" android:theme="@style/Theme.DroidExtend.Settings"
 *       android:screenOrientation="fullUser"
 *       android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|keyboardHidden|uiMode|density" />
 */
public class UpdateActivity extends Activity {

    private static final int C_BG = 0xFF121212;
    private static final int C_SURFACE = 0xFF1E1E1E;
    private static final int C_SURFACE_HI = 0xFF2C2C2C;
    private static final int C_CARD_STROKE = 0xFF2A2A2A;
    private static final int C_DIVIDER = 0xFF2E2E2E;
    private static final int C_TEXT = 0xFFE6E6E6;
    private static final int C_DIM = 0xFFADADAD;
    private static final int C_ACCENT = 0xFF80CBC4;
    private static final int C_ON_ACCENT = 0xFF003731;
    private static final int C_ERROR = 0xFFCF6679;
    private static final int C_ACCENT_PRESSED = 0xFFA5DED9;
    private static final int C_SECONDARY_PRESSED = 0xFF3B3B3B;

    private static final int MAX_NOTES_CHARS = 520;

    private String currentName = "";
    private long currentCode = 0L;

    private Button btnCheck;
    private Button btnInstall;
    private TextView btnBack;
    private TextView btnOpenPage;
    private TextView tvCurrent;
    private TextView tvStatusTitle;
    private TextView tvStatusDetail;
    private TextView tvProgress;
    private TextView tvNotes;
    private TextView tvNotesHint;
    private LinearLayout progressBlock;
    private LinearLayout notesCard;
    private ProgressBar progressBar;

    private UpdateInfo available;
    private boolean hasUpdate;
    private boolean checking;
    private boolean downloading;
    private boolean installing;
    private boolean awaitingPermission;
    private boolean installFailed;
    private File downloadedFile;

    // ------------------------------------------------------------------ lifecycle

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // Same stored language choice MainActivity applies; UpdateActivity can be
        // launched directly (adb / notification) without MainActivity having run.
        SharedPreferences sp = getSharedPreferences("droidextend", MODE_PRIVATE);
        Lang.set(Lang.resolve(sp.getString("lang", Lang.AUTO), getResources().getConfiguration().locale));

        currentName = AppUpdater.currentVersionName(this);
        currentCode = AppUpdater.currentVersionCode(this);
        buildUi();
        hideSystemUi();

        // A new version's first start lands here through MainActivity (lead's one-line
        // hook) or through this screen: drop packages older than what is installed.
        try {
            AppUpdater.cleanupOldPackages(this);
        } catch (Throwable ignored) {
            // Cleanup must never keep the screen from opening.
        }
        showIdle();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (awaitingPermission) {
            awaitingPermission = false;
            if (AppUpdater.canInstallPackages(this)) {
                // Back from the settings screen with the permission granted: continue.
                if (downloadedFile != null && downloadedFile.isFile()) {
                    startInstall();
                }
            } else if (hasUpdate && available != null && downloadedFile != null) {
                installing = false;
                installFailed = true;
                setStatus(t("尚未授予安装权限", "Permission not granted"),
                        t("请在系统设置中允许 DroidExtend「安装未知应用」，然后再次点击「下载并安装」。",
                                "Allow DroidExtend to \"install unknown apps\" in system settings, then tap \"Download & install\" again."),
                        C_ERROR);
                refreshButtons();
            }
        }
    }

    @Override
    protected void onDestroy() {
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        AppUpdater.clearInstallListener();
        super.onDestroy();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            hideSystemUi();
        }
    }

    private void hideSystemUi() {
        getWindow().getDecorView().setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
    }

    // ------------------------------------------------------------------ UI build

    private int dp(float value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private static String t(String zh, String en) {
        return Lang.t(zh, en);
    }

    private GradientDrawable rounded(int fill, float radiusPx, int strokePx, int strokeColor) {
        GradientDrawable g = new GradientDrawable();
        g.setShape(GradientDrawable.RECTANGLE);
        g.setColor(fill);
        g.setCornerRadius(radiusPx);
        if (strokePx > 0) {
            g.setStroke(strokePx, strokeColor);
        }
        return g;
    }

    private StateListDrawable buttonBackground(int normal, int pressed, float radiusPx, int strokePx, int strokeColor) {
        StateListDrawable states = new StateListDrawable();
        states.addState(new int[] {android.R.attr.state_enabled, android.R.attr.state_pressed},
                rounded(pressed, radiusPx, strokePx, strokeColor));
        states.addState(new int[] {}, rounded(normal, radiusPx, strokePx, strokeColor));
        return states;
    }

    private Button makeButton() {
        Button b = new Button(this);
        b.setAllCaps(false);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        b.setTypeface(Typeface.DEFAULT_BOLD);
        b.setGravity(Gravity.CENTER);
        b.setIncludeFontPadding(false);
        b.setMinHeight(dp(48));
        b.setMinimumHeight(dp(48));
        b.setPadding(dp(16), dp(12), dp(16), dp(12));
        b.setStateListAnimator(null);
        return b;
    }

    private void applyPrimaryStyle(Button b) {
        b.setTextColor(C_ON_ACCENT);
        b.setBackground(buttonBackground(C_ACCENT, C_ACCENT_PRESSED, dp(12), 0, 0));
    }

    private void applySecondaryStyle(Button b) {
        b.setTextColor(C_ACCENT);
        b.setBackground(buttonBackground(C_SURFACE_HI, C_SECONDARY_PRESSED, dp(12), Math.max(1, dp(1)), 0x6680CBC4));
    }

    private void buildUi() {
        android.widget.FrameLayout root = new android.widget.FrameLayout(this);
        root.setBackgroundColor(C_BG);

        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        root.addView(page, new android.widget.FrameLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.MATCH_PARENT));

        // ---- top bar: back button + title + small badge
        LinearLayout topBar = new LinearLayout(this);
        topBar.setOrientation(LinearLayout.HORIZONTAL);
        topBar.setGravity(Gravity.CENTER_VERTICAL);
        topBar.setPadding(dp(14), dp(8), dp(22), dp(4));

        btnBack = new TextView(this);
        btnBack.setText("←");
        btnBack.setTextSize(TypedValue.COMPLEX_UNIT_SP, 24);
        btnBack.setTextColor(C_TEXT);
        btnBack.setGravity(Gravity.CENTER);
        btnBack.setIncludeFontPadding(false);
        btnBack.setContentDescription(t("返回", "Back"));
        btnBack.setBackground(rounded(C_SURFACE_HI, dp(12), dp(1), 0xFF3A3A3A));
        btnBack.setClickable(true);
        btnBack.setFocusable(true);
        btnBack.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                finish();
            }
        });
        LinearLayout.LayoutParams backLp = new LinearLayout.LayoutParams(dp(44), dp(44));
        topBar.addView(btnBack, backLp);

        TextView title = new TextView(this);
        title.setText(t("检查更新", "Check for updates"));
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 21);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextColor(C_TEXT);
        title.setIncludeFontPadding(false);
        LinearLayout.LayoutParams titleLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        titleLp.leftMargin = dp(14);
        topBar.addView(title, titleLp);

        TextView badge = new TextView(this);
        badge.setText(t("应用内更新", "In-app update"));
        badge.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        badge.setTextColor(C_ACCENT);
        badge.setGravity(Gravity.CENTER);
        badge.setIncludeFontPadding(false);
        badge.setBackground(rounded(0x1A80CBC4, dp(20), dp(1), 0x3380CBC4));
        badge.setPadding(dp(12), dp(6), dp(12), dp(6));
        LinearLayout.LayoutParams badgeLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        badgeLp.leftMargin = dp(14);
        topBar.addView(badge, badgeLp);

        page.addView(topBar, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        // ---- scrollable body, centered and capped like the settings page
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setOverScrollMode(View.OVER_SCROLL_NEVER);

        LinearLayout center = new LinearLayout(this);
        center.setOrientation(LinearLayout.VERTICAL);
        center.setGravity(Gravity.CENTER_HORIZONTAL);
        center.setPadding(dp(20), dp(10), dp(20), dp(28));

        int screenWidth = getResources().getDisplayMetrics().widthPixels;
        int contentWidth = Math.min(screenWidth - dp(40), dp(720));
        LinearLayout content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        center.addView(content, new LinearLayout.LayoutParams(
                contentWidth, LinearLayout.LayoutParams.WRAP_CONTENT));
        scroll.addView(center, new ScrollView.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        page.addView(scroll, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f));

        // ---- main status card
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(rounded(C_SURFACE, dp(20), Math.max(1, dp(1)), C_CARD_STROKE));
        card.setPadding(dp(22), dp(20), dp(22), dp(22));
        content.addView(card, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        TextView currentLabel = new TextView(this);
        currentLabel.setText(t("当前版本", "Installed version"));
        currentLabel.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        currentLabel.setTextColor(C_DIM);
        currentLabel.setIncludeFontPadding(false);
        card.addView(currentLabel);

        tvCurrent = new TextView(this);
        tvCurrent.setTextSize(TypedValue.COMPLEX_UNIT_SP, 30);
        tvCurrent.setTypeface(Typeface.DEFAULT_BOLD);
        tvCurrent.setTextColor(C_TEXT);
        tvCurrent.setIncludeFontPadding(false);
        LinearLayout.LayoutParams curLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        curLp.topMargin = dp(6);
        card.addView(tvCurrent, curLp);

        View divider = new View(this);
        divider.setBackgroundColor(C_DIVIDER);
        LinearLayout.LayoutParams divLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, Math.max(1, dp(1)));
        divLp.topMargin = dp(18);
        divLp.bottomMargin = dp(18);
        card.addView(divider, divLp);

        tvStatusTitle = new TextView(this);
        tvStatusTitle.setTextSize(TypedValue.COMPLEX_UNIT_SP, 21);
        tvStatusTitle.setTypeface(Typeface.DEFAULT_BOLD);
        tvStatusTitle.setTextColor(C_TEXT);
        tvStatusTitle.setLineSpacing(0f, 1.18f);
        card.addView(tvStatusTitle, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        tvStatusDetail = new TextView(this);
        tvStatusDetail.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        tvStatusDetail.setTextColor(C_DIM);
        tvStatusDetail.setLineSpacing(0f, 1.38f);
        LinearLayout.LayoutParams detailLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        detailLp.topMargin = dp(9);
        card.addView(tvStatusDetail, detailLp);

        progressBlock = new LinearLayout(this);
        progressBlock.setOrientation(LinearLayout.VERTICAL);
        progressBar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progressBar.setMax(100);
        progressBar.setProgress(0);
        progressBar.setProgressTintList(ColorStateList.valueOf(C_ACCENT));
        progressBar.setProgressBackgroundTintList(ColorStateList.valueOf(C_SURFACE_HI));
        progressBlock.addView(progressBar, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(8)));

        tvProgress = new TextView(this);
        tvProgress.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        tvProgress.setTextColor(C_DIM);
        tvProgress.setIncludeFontPadding(false);
        LinearLayout.LayoutParams progLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        progLp.topMargin = dp(10);
        progressBlock.addView(tvProgress, progLp);
        LinearLayout.LayoutParams blockLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        blockLp.topMargin = dp(18);
        card.addView(progressBlock, blockLp);

        // ---- actions
        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout.LayoutParams actionsLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        actionsLp.topMargin = dp(18);
        content.addView(actions, actionsLp);

        btnCheck = makeButton();
        btnCheck.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                startCheck();
            }
        });
        actions.addView(btnCheck, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f));

        btnInstall = makeButton();
        btnInstall.setText(t("下载并安装", "Download & install"));
        btnInstall.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                onInstallButton();
            }
        });
        LinearLayout.LayoutParams installLp = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        installLp.leftMargin = dp(12);
        actions.addView(btnInstall, installLp);

        btnOpenPage = new TextView(this);
        btnOpenPage.setText(t("在浏览器中打开发布页", "Open the release page in a browser"));
        btnOpenPage.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        btnOpenPage.setTextColor(C_ACCENT);
        btnOpenPage.setGravity(Gravity.CENTER);
        btnOpenPage.setPadding(dp(14), dp(14), dp(14), dp(14));
        btnOpenPage.setClickable(true);
        btnOpenPage.setFocusable(true);
        btnOpenPage.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                openReleasePage();
            }
        });
        LinearLayout.LayoutParams linkLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        linkLp.topMargin = dp(4);
        content.addView(btnOpenPage, linkLp);

        // ---- release notes card (hidden until an update is found)
        notesCard = new LinearLayout(this);
        notesCard.setOrientation(LinearLayout.VERTICAL);
        notesCard.setBackground(rounded(C_SURFACE, dp(20), Math.max(1, dp(1)), C_CARD_STROKE));
        notesCard.setPadding(dp(22), dp(20), dp(22), dp(20));
        LinearLayout.LayoutParams notesLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        notesLp.topMargin = dp(20);
        content.addView(notesCard, notesLp);

        TextView notesTitle = new TextView(this);
        notesTitle.setText(t("更新说明", "What's new"));
        notesTitle.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        notesTitle.setTypeface(Typeface.DEFAULT_BOLD);
        notesTitle.setTextColor(C_ACCENT);
        notesCard.addView(notesTitle);

        tvNotes = new TextView(this);
        tvNotes.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        tvNotes.setTextColor(C_TEXT);
        tvNotes.setLineSpacing(0f, 1.42f);
        LinearLayout.LayoutParams notesTextLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        notesTextLp.topMargin = dp(12);
        notesCard.addView(tvNotes, notesTextLp);

        tvNotesHint = new TextView(this);
        tvNotesHint.setText(t("以上为更新说明摘要，完整内容请打开发布页查看。",
                "Summary of the release notes. Open the release page for the full text."));
        tvNotesHint.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        tvNotesHint.setTextColor(C_DIM);
        tvNotesHint.setLineSpacing(0f, 1.3f);
        LinearLayout.LayoutParams hintLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        hintLp.topMargin = dp(12);
        notesCard.addView(tvNotesHint, hintLp);

        // ---- footer
        TextView footer = new TextView(this);
        footer.setText(t("更新来自 GitHub Releases，安装包校验通过后才会交给系统安装。\n下载的安装包保存在应用缓存目录，新版本首次启动时自动删除。",
                "Updates come from GitHub Releases; packages are verified before the system installer sees them.\nDownloaded packages live in the app cache and are removed automatically when the new version first starts."));
        footer.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        footer.setTextColor(C_DIM);
        footer.setGravity(Gravity.CENTER_HORIZONTAL);
        footer.setLineSpacing(0f, 1.4f);
        LinearLayout.LayoutParams footerLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        footerLp.topMargin = dp(18);
        footerLp.leftMargin = dp(4);
        footerLp.rightMargin = dp(4);
        content.addView(footer, footerLp);

        setContentView(root);
    }

    // ------------------------------------------------------------------ state + rendering

    private void showIdle() {
        progressBlock.setVisibility(View.GONE);
        notesCard.setVisibility(View.GONE);
        tvProgress.setText("");
        setStatus(t("检查 DroidExtend 的新版本", "Check for a new DroidExtend release"),
                t("从 GitHub Releases 获取最新发布（含测试版），并与当前安装的版本比较。",
                        "Reads the latest releases from GitHub Releases (prereleases included) and compares them with this installation."),
                C_TEXT);
        refreshButtons();
    }

    private void setStatus(String title, String detail, int titleColor) {
        tvStatusTitle.setText(title);
        tvStatusTitle.setTextColor(titleColor);
        tvStatusDetail.setText(detail == null ? "" : detail);
    }

    private String displayVersion() {
        String v = currentName.isEmpty() ? "?" : currentName;
        return "v" + v + (currentCode > 0L ? " (" + currentCode + ")" : "");
    }

    private boolean downloadedFileUsable() {
        return available != null && downloadedFile != null && downloadedFile.isFile()
                && downloadedFile.length() == available.apkSize;
    }

    private void refreshButtons() {
        boolean busy = checking || downloading || installing;

        btnCurrent();
        if (hasUpdate && available != null) {
            btnCheck.setText(checking ? t("正在检查…", "Checking…") : t("重新检查", "Check again"));
            applySecondaryStyle(btnCheck);
        } else {
            btnCheck.setText(checking ? t("正在检查…", "Checking…") : t("检查更新", "Check for updates"));
            applyPrimaryStyle(btnCheck);
        }
        btnCheck.setEnabled(!busy);
        btnCheck.setAlpha(busy ? 0.45f : 1f);

        if (hasUpdate && available != null) {
            btnInstall.setVisibility(View.VISIBLE);
            applyPrimaryStyle(btnInstall);
            boolean enabled = !busy;
            if (installing) {
                btnInstall.setText(t("正在安装…", "Installing…"));
            } else if (downloading) {
                btnInstall.setText(t("正在下载…", "Downloading…"));
            } else if (installFailed) {
                btnInstall.setText(t("重试安装", "Retry install"));
            } else if (downloadedFileUsable()) {
                btnInstall.setText(t("安装更新", "Install update"));
            } else {
                btnInstall.setText(t("下载并安装", "Download & install"));
            }
            btnInstall.setEnabled(enabled);
            btnInstall.setAlpha(enabled ? 1f : 0.45f);
        } else {
            btnInstall.setVisibility(View.GONE);
        }
    }

    private void btnCurrent() {
        tvCurrent.setText(displayVersion());
    }

    private void showNotes(String notes) {
        String summary = summarize(notes, MAX_NOTES_CHARS);
        if (summary.isEmpty()) {
            notesCard.setVisibility(View.GONE);
            return;
        }
        tvNotes.setText(summary);
        notesCard.setVisibility(View.VISIBLE);
    }

    /** Trim, squeeze blank runs, cut on a line boundary near {@code max} chars and mark the cut. */
    static String summarize(String notes, int max) {
        if (notes == null) {
            return "";
        }
        String s = notes.replace("\r\n", "\n").replace('\r', '\n').trim();
        while (s.contains("\n\n\n")) {
            s = s.replace("\n\n\n", "\n\n");
        }
        if (s.length() <= max) {
            return s;
        }
        int end = max;
        if (end > 0 && Character.isHighSurrogate(s.charAt(end - 1))) {
            end--;
        }
        int newline = s.lastIndexOf('\n', end);
        if (newline > max * 2 / 3) {
            end = newline;
        }
        return s.substring(0, end).trim() + "\n…";
    }

    private static String formatSize(long bytes) {
        if (bytes < 0L) {
            return "?";
        }
        if (bytes >= 1024L * 1024L) {
            return String.format(Locale.ROOT, "%.2f MB", bytes / (1024.0 * 1024.0));
        }
        if (bytes >= 1024L) {
            return String.format(Locale.ROOT, "%.1f KB", bytes / 1024.0);
        }
        return bytes + " B";
    }

    // ------------------------------------------------------------------ actions

    private void startCheck() {
        if (checking || downloading || installing) {
            return;
        }
        checking = true;
        installFailed = false;
        progressBlock.setVisibility(View.GONE);
        tvProgress.setText("");
        setStatus(t("正在检查更新…", "Checking for updates…"),
                t("正在连接 GitHub Releases（api.github.com）…", "Contacting GitHub Releases (api.github.com)…"),
                C_ACCENT);
        refreshButtons();
        AppUpdater.check(getApplicationContext(), new AppUpdater.CheckCallback() {
            @Override
            public void onResult(UpdateResult result) {
                if (isFinishing() || isDestroyed()) {
                    return;
                }
                checking = false;
                onCheckResult(result);
            }
        });
    }

    private void onCheckResult(UpdateResult result) {
        if (result == null) {
            result = UpdateResult.failure(t("未知错误，请重试。", "Unknown error. Please try again."));
        }
        if (!result.ok) {
            available = null;
            hasUpdate = false;
            downloadedFile = null;
            installFailed = false;
            progressBlock.setVisibility(View.GONE);
            notesCard.setVisibility(View.GONE);
            setStatus(t("检查更新失败", "Update check failed"), result.error, C_ERROR);
            refreshButtons();
            return;
        }
        available = result.info;
        hasUpdate = result.newer;
        installFailed = false;
        progressBlock.setVisibility(View.GONE);
        progressBar.setProgress(0);
        tvProgress.setText("");
        if (hasUpdate) {
            File existing = AppUpdater.apkFileFor(this, available);
            downloadedFile = (existing.isFile() && existing.length() == available.apkSize) ? existing : null;
            String title = t("发现新版本 ", "New version available: ") + "v" + available.version
                    + (available.prerelease ? t("（测试版）", " (prerelease)") : "");
            StringBuilder detail = new StringBuilder();
            detail.append(t("当前 ", "Installed ")).append("v").append(currentName.isEmpty() ? "?" : currentName)
                    .append(t(" → 最新 ", " → latest ")).append("v").append(available.version);
            detail.append("\n").append(t("安装包 ", "Package ")).append(formatSize(available.apkSize));
            if (available.publishedAt.length() >= 10) {
                detail.append(" · ").append(t("发布于 ", "published ")).append(available.publishedAt, 0, 10);
            }
            detail.append("\n").append(available.sha256.isEmpty()
                    ? t("校验方式：大小、包名/版本、签名（发布信息未提供 SHA-256）",
                            "Verification: size, package/version, signer (no SHA-256 in the release metadata)")
                    : t("校验方式：SHA-256、大小、包名/版本、签名",
                            "Verification: SHA-256, size, package/version, signer"));
            setStatus(title, detail.toString(), C_ACCENT);
            showNotes(available.notes);
        } else {
            downloadedFile = null;
            notesCard.setVisibility(View.GONE);
            String detail = t("最新发布版本为 ", "The latest published release is ") + "v" + available.version
                    + t("，当前版本 ", "; the installed version ") + "v"
                    + (currentName.isEmpty() ? "?" : currentName) + t(" 无需更新。", " is up to date.");
            setStatus(t("已是最新版本", "You're up to date"), detail, C_TEXT);
        }
        refreshButtons();
    }

    private void onInstallButton() {
        if (checking || downloading || installing || available == null || !hasUpdate) {
            return;
        }
        if (downloadedFileUsable()) {
            startInstall();
        } else {
            startDownload();
        }
    }

    private void startDownload() {
        if (downloading || checking || installing || !hasUpdate || available == null) {
            return;
        }
        downloading = true;
        installFailed = false;
        downloadedFile = null;
        progressBlock.setVisibility(View.VISIBLE);
        progressBar.setProgress(0);
        tvProgress.setText(t("准备下载…", "Preparing download…"));
        setStatus(t("正在下载 ", "Downloading ") + "v" + available.version + "…",
                t("从 GitHub Releases 下载，完成后会校验大小、SHA-256、包名/版本与签名。",
                        "Fetching from GitHub Releases. The package is then checked for size, SHA-256, package/version and signer."),
                C_ACCENT);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        refreshButtons();
        AppUpdater.download(getApplicationContext(), available, new AppUpdater.DownloadCallback() {
            @Override
            public void onProgress(int percent, long downloaded, long total) {
                if (isFinishing() || isDestroyed() || !downloading) {
                    return;
                }
                progressBar.setProgress(percent);
                tvProgress.setText(t("已下载 ", "Downloaded ") + percent + "% · "
                        + formatSize(downloaded) + " / " + formatSize(total));
            }

            @Override
            public void onFinished(File apkFile, String error) {
                if (isFinishing() || isDestroyed() || !downloading) {
                    return;
                }
                downloading = false;
                getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                if (error != null || apkFile == null) {
                    downloadedFile = null;
                    installFailed = false;
                    progressBlock.setVisibility(View.GONE);
                    setStatus(t("下载失败", "Download failed"),
                            error == null ? t("未知错误，请重试。", "Unknown error. Please try again.") : error,
                            C_ERROR);
                    refreshButtons();
                    return;
                }
                downloadedFile = apkFile;
                progressBar.setProgress(100);
                tvProgress.setText(t("已下载 100% · 校验通过", "Downloaded 100% · verified"));
                startInstall();
            }
        });
    }

    private void startInstall() {
        if (downloadedFile == null || !downloadedFile.isFile() || available == null) {
            downloadedFile = null;
            refreshButtons();
            return;
        }
        installing = true;
        installFailed = false;
        refreshButtons();
        AppUpdater.InstallOutcome outcome = AppUpdater.install(this, downloadedFile, new AppUpdater.InstallListener() {
            @Override
            public void onInstallStatus(int status, String message) {
                if (isFinishing() || isDestroyed()) {
                    return;
                }
                handleInstallStatus(status, message);
            }
        });
        switch (outcome.code) {
            case AppUpdater.INSTALL_NEEDS_PERMISSION:
                installing = false;
                awaitingPermission = true;
                setStatus(t("需要安装权限", "Permission needed"),
                        t("请在接下来的系统设置中允许 DroidExtend「安装未知应用」。返回本页后会自动继续安装。",
                                "Allow DroidExtend to \"install unknown apps\" in the system settings that just opened. Installation continues automatically when you come back."),
                        C_ACCENT);
                refreshButtons();
                break;
            case AppUpdater.INSTALL_BROWSER_FALLBACK:
                installing = false;
                setStatus(t("已打开浏览器", "Browser opened"),
                        t("Android 7.0 以下不支持应用内安装，已在浏览器打开发布页，请手动下载并安装。",
                                "In-app installation needs Android 7.0 or newer. The release page was opened in a browser; download and install manually."),
                        C_ACCENT);
                refreshButtons();
                break;
            case AppUpdater.INSTALL_ERROR:
                installing = false;
                installFailed = true;
                setStatus(t("无法启动安装", "Couldn't start installation"), outcome.message, C_ERROR);
                refreshButtons();
                break;
            case AppUpdater.INSTALL_STARTED:
            default:
                // Wait for InstallListener; STATUS_PENDING_USER_ACTION usually arrives at once.
                setStatus(t("正在打开系统安装程序…", "Opening the system installer…"),
                        t("请稍候。", "One moment."), C_ACCENT);
                refreshButtons();
                break;
        }
    }

    private void handleInstallStatus(int status, String message) {
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            installing = true;
            installFailed = false;
            setStatus(t("请在系统界面确认安装", "Confirm the installation"),
                    t("系统安装程序已打开：请选择「安装」或「更新」。安装完成后，新版本首次启动会自动删除安装包。",
                            "The system installer is open: choose \"Install\" or \"Update\". The package is cleaned up when the new version first starts."),
                    C_ACCENT);
            refreshButtons();
            return;
        }
        if (status == PackageInstaller.STATUS_SUCCESS) {
            installing = false;
            installFailed = false;
            downloadedFile = null;
            hasUpdate = false;
            available = null;
            progressBlock.setVisibility(View.GONE);
            notesCard.setVisibility(View.GONE);
            setStatus(t("安装成功", "Installed"),
                    t("新版本已安装完成，安装包将在新版本首次启动时自动删除。",
                            "The new version is installed. The downloaded package is removed automatically when it first starts."),
                    C_ACCENT);
            refreshButtons();
            return;
        }
        installing = false;
        installFailed = true;
        String detail;
        if (status == PackageInstaller.STATUS_FAILURE_ABORTED) {
            detail = t("已取消安装。", "Installation was cancelled.");
        } else if (status == PackageInstaller.STATUS_FAILURE_STORAGE) {
            detail = t("安装失败：设备存储空间不足。", "Installation failed: the device is out of storage.");
        } else if (status == PackageInstaller.STATUS_FAILURE_CONFLICT) {
            detail = t("安装失败：安装包与已安装应用发生冲突。",
                    "Installation failed: the package conflicts with the installed app.");
        } else if (status == PackageInstaller.STATUS_FAILURE_INCOMPATIBLE) {
            detail = t("安装失败：安装包与当前系统不兼容。",
                    "Installation failed: the package is incompatible with this system.");
        } else if (status == PackageInstaller.STATUS_FAILURE_INVALID) {
            detail = t("安装失败：系统认为安装包无效。", "Installation failed: the system rejected the package as invalid.");
        } else {
            detail = t("系统安装失败（代码 ", "System installation failed (code ") + status + "）。";
        }
        if (message != null && !message.trim().isEmpty()) {
            detail += " " + t("系统信息：", "System message: ") + message.trim();
        }
        if (downloadedFile != null && downloadedFile.isFile()) {
            detail += t(" 安装包仍保存在应用缓存中，可点击「重试安装」。",
                    " The package is still in the app cache; tap \"Retry install\".");
        }
        setStatus(t("安装未完成", "Installation not completed"), detail, C_ERROR);
        refreshButtons();
    }

    private void openReleasePage() {
        String url = AppUpdater.RELEASES_PAGE;
        if (available != null && available.htmlUrl != null && available.htmlUrl.startsWith("https://github.com/")) {
            url = available.htmlUrl;
        }
        try {
            Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
            intent.addCategory(Intent.CATEGORY_BROWSABLE);
            startActivity(intent);
        } catch (ActivityNotFoundException e) {
            setStatus(t("无法打开浏览器", "Couldn't open a browser"),
                    t("没有找到可用的浏览器。请手动访问：", "No browser is available. Open this address manually: ") + url,
                    C_ERROR);
            refreshButtons();
        } catch (Exception e) {
            setStatus(t("无法打开浏览器", "Couldn't open a browser"),
                    t("打开发布页失败：", "Couldn't open the release page: ") + e.getClass().getSimpleName(),
                    C_ERROR);
            refreshButtons();
        }
    }
}
