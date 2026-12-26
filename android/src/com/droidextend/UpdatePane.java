package com.droidextend;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.content.res.ColorStateList;
import android.net.Uri;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;

import java.io.File;
import java.util.Locale;

/**
 * Inline "check for updates" panel shown in the About page of
 * {@link SettingsActivity}.  It replaces the old full-screen update page:
 * the right-hand settings column now holds everything in place --
 *
 * <pre>
 *   Installed version                    [ Check for updates ]
 *   v3.4.0 (87)
 *   --- status title / detail ---
 *   [========== progress bar ==========]
 *   Downloaded 42% · 0.30 MB / 0.70 MB
 *
 *   [ Download &amp; install ]   Open release page
 *
 *   What's new
 *   ...release notes summary...
 * </pre>
 *
 * <p>The panel is plain platform UI styled with {@link ShellUi} so it matches
 * the rest of Settings.  It is a vertical {@code LinearLayout} with
 * {@code MATCH_PARENT x WRAP_CONTENT} layout parameters and no ScrollView of
 * its own: the host adds {@link #view()} to its scrolling right column.
 *
 * <h3>Contract with the host</h3>
 * <pre>
 *   pane = new UpdatePane(this);
 *   aboutColumn.addView(pane.view());
 *   // SettingsActivity.onResume():  pane.onResume();
 *   // SettingsActivity.onDestroy(): pane.onDestroy();
 * </pre>
 * When the host was opened with {@code check_update=true} (the "Update" button
 * of the connection prompt), the panel starts a check once both {@link #view()}
 * and {@link #onResume()} have been called, then consumes that extra.
 *
 * <p>Everything the panel does is user initiated except that automatic check:
 * it never downloads or installs without a tap on "Download &amp; install".
 * {@link AppUpdater} runs all network and file I/O on worker threads and posts
 * its callbacks to the main looper; the panel additionally ignores late
 * callbacks after {@link #onDestroy()}.
 */
public final class UpdatePane {

    private static final int MAX_NOTES_CHARS = 520;

    private static final int WRAP = LinearLayout.LayoutParams.WRAP_CONTENT;
    private static final int MATCH = LinearLayout.LayoutParams.MATCH_PARENT;

    private final Activity host;
    private final Context app;
    private final ShellUi ui;

    private final LinearLayout root;
    private TextView tvCurrent;
    private Button btnCheck;
    private Button btnInstall;
    private Button btnOpenPage;
    private TextView tvStatusTitle;
    private TextView tvStatusDetail;
    private LinearLayout progressBlock;
    private ProgressBar progressBar;
    private TextView tvProgress;
    private LinearLayout notesCard;
    private TextView tvNotesTitle;
    private TextView tvNotes;

    private String currentName = "";
    private long currentCode = 0L;

    private UpdateInfo available;
    private boolean hasUpdate;
    private boolean checking;
    private boolean downloading;
    private boolean installing;
    private boolean awaitingPermission;
    private boolean installFailed;
    private File downloadedFile;

    // ---- host lifecycle
    private boolean viewAttached;
    private boolean resumed;
    private boolean autoCheckDone;
    private boolean destroyed;

    // ------------------------------------------------------------------ construction

    /**
     * Builds the panel.  Call on the main thread, typically from
     * {@code SettingsActivity.onCreate}.  The view is available at once via
     * {@link #view()}; nothing touches the network until {@link #onResume()}
     * has run too.
     */
    public UpdatePane(Activity host) {
        if (host == null) {
            throw new IllegalArgumentException("host == null");
        }
        this.host = host;
        Context application = host.getApplicationContext();
        this.app = application != null ? application : host;
        this.ui = new ShellUi(host);
        this.currentName = AppUpdater.currentVersionName(host);
        this.currentCode = AppUpdater.currentVersionCode(host);

        // A new version's first start normally lands in MainActivity, which
        // calls AppUpdater.cleanupOldPackages().  Opening Settings first used
        // to be covered by the old update page's onCreate; keep that hook here so
        // packages older than the running version are dropped from either
        // entry point.  Never let cleanup keep the panel from building.
        try {
            AppUpdater.cleanupOldPackages(app);
        } catch (Throwable ignored) {
            // Cleanup is best effort.
        }

        this.root = buildUi();
        showIdle();
    }

    /** The whole update section, ready to be added to the host's right column. */
    public View view() {
        viewAttached = true;
        maybeAutoCheck();
        return root;
    }

    /**
     * Forward from the host's {@code onResume()}: continues a pending install
     * after the user returns from the "install unknown apps" system screen,
     * and lets a requested automatic check start once the view is in place.
     */
    public void onResume() {
        if (destroyed) {
            return;
        }
        resumed = true;
        if (awaitingPermission) {
            awaitingPermission = false;
            if (AppUpdater.canInstallPackages(host)) {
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
                        ShellUi.ERROR);
                refreshButtons();
            }
        }
        maybeAutoCheck();
    }

    /**
     * Forward from the host's {@code onDestroy()}: stops listening for install
     * results and makes every late callback a no-op.  The panel can be
     * discarded after this; do not reuse it.
     */
    public void onDestroy() {
        destroyed = true;
        try {
            host.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        } catch (Throwable ignored) {
            // Window already gone.
        }
        AppUpdater.clearInstallListener();
    }

    // ------------------------------------------------------------------ helpers

    private int dp(float value) {
        return ui.dp(value);
    }

    private static String t(String zh, String en) {
        return Lang.t(zh, en);
    }

    private void applyPrimaryStyle(Button b) {
        b.setTextColor(ShellUi.ON_ACCENT);
        b.setBackground(ui.ripple(ShellUi.BTN, 8f, 0x33000000));
        b.setPadding(dp(16), dp(9), dp(16), dp(9));
    }

    private void applySecondaryStyle(Button b) {
        b.setTextColor(ShellUi.TEXT);
        b.setBackground(ui.ripple(ShellUi.FIELD, 8f, ShellUi.LINE, 0x24FFFFFF));
        b.setPadding(dp(16), dp(9), dp(16), dp(9));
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

    /**
     * Trim, squeeze blank runs, cut on a line boundary near {@code max} chars
     * and mark the cut.  Same rule the old update page used.
     */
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

    // ------------------------------------------------------------------ UI build

    private LinearLayout buildUi() {
        LinearLayout root = new LinearLayout(host);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setLayoutParams(new LinearLayout.LayoutParams(MATCH, WRAP));

        // ---- status card: installed version + check button + status + progress
        LinearLayout card = ui.card();
        card.setPadding(dp(16), dp(14), dp(16), dp(14));

        LinearLayout header = new LinearLayout(host);
        header.setOrientation(LinearLayout.HORIZONTAL);
        header.setGravity(Gravity.CENTER_VERTICAL);

        LinearLayout versionBox = new LinearLayout(host);
        versionBox.setOrientation(LinearLayout.VERTICAL);
        versionBox.addView(ui.text(t("当前版本", "Installed version"), 11.5f, ShellUi.DIM, false));
        tvCurrent = ui.text("", 18f, ShellUi.TEXT, true);
        LinearLayout.LayoutParams curLp = new LinearLayout.LayoutParams(WRAP, WRAP);
        curLp.topMargin = dp(2);
        versionBox.addView(tvCurrent, curLp);
        header.addView(versionBox, new LinearLayout.LayoutParams(0, WRAP, 1f));

        btnCheck = ui.primaryButton(t("检查更新", "Check for updates"));
        btnCheck.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
        btnCheck.setMinWidth(dp(96));
        btnCheck.setMinimumWidth(dp(96));
        btnCheck.setMinHeight(dp(40));
        btnCheck.setMinimumHeight(dp(40));
        btnCheck.setPadding(dp(16), dp(9), dp(16), dp(9));
        btnCheck.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                startCheck();
            }
        });
        header.addView(btnCheck, new LinearLayout.LayoutParams(WRAP, WRAP));
        card.addView(header, new LinearLayout.LayoutParams(MATCH, WRAP));

        tvStatusTitle = ui.text("", 15f, ShellUi.TEXT, true);
        tvStatusTitle.setLineSpacing(0f, 1.18f);
        LinearLayout.LayoutParams stLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        stLp.topMargin = dp(14);
        card.addView(tvStatusTitle, stLp);

        tvStatusDetail = ui.text("", 12.5f, ShellUi.DIM, false);
        tvStatusDetail.setLineSpacing(0f, 1.38f);
        LinearLayout.LayoutParams sdLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        sdLp.topMargin = dp(4);
        card.addView(tvStatusDetail, sdLp);

        progressBlock = new LinearLayout(host);
        progressBlock.setOrientation(LinearLayout.VERTICAL);
        progressBar = new ProgressBar(host, null, android.R.attr.progressBarStyleHorizontal);
        progressBar.setMax(100);
        progressBar.setProgress(0);
        progressBar.setProgressTintList(ColorStateList.valueOf(ShellUi.ACCENT));
        progressBar.setProgressBackgroundTintList(ColorStateList.valueOf(ShellUi.LINE2));
        progressBlock.addView(progressBar, new LinearLayout.LayoutParams(MATCH, dp(8)));

        tvProgress = ui.text("", 12.5f, ShellUi.DIM, false);
        LinearLayout.LayoutParams pgLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        pgLp.topMargin = dp(8);
        progressBlock.addView(tvProgress, pgLp);

        LinearLayout.LayoutParams pbLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        pbLp.topMargin = dp(14);
        card.addView(progressBlock, pbLp);

        root.addView(card, new LinearLayout.LayoutParams(MATCH, WRAP));

        // ---- action row: download & install (only with an update) + release page link
        LinearLayout actions = new LinearLayout(host);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        actions.setGravity(Gravity.CENTER_VERTICAL);

        btnInstall = ui.primaryButton(t("下载并安装", "Download & install"));
        btnInstall.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
        btnInstall.setPadding(dp(18), dp(10), dp(18), dp(10));
        btnInstall.setMinHeight(dp(42));
        btnInstall.setMinimumHeight(dp(42));
        btnInstall.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                onInstallButton();
            }
        });
        actions.addView(btnInstall, new LinearLayout.LayoutParams(WRAP, WRAP));

        btnOpenPage = ui.textButton(t("打开下载页", "Open release page"));
        btnOpenPage.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                openReleasePage();
            }
        });
        LinearLayout.LayoutParams opLp = new LinearLayout.LayoutParams(WRAP, WRAP);
        opLp.leftMargin = dp(6);
        actions.addView(btnOpenPage, opLp);

        LinearLayout.LayoutParams actLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        actLp.topMargin = dp(10);
        root.addView(actions, actLp);

        // ---- release notes card (hidden until an update is found)
        notesCard = ui.card();
        notesCard.setPadding(dp(16), dp(12), dp(16), dp(12));

        tvNotesTitle = ui.text(t("更新说明", "What's new"), 12.5f, ShellUi.ACCENT, true);
        notesCard.addView(tvNotesTitle);

        tvNotes = ui.text("", 13f, ShellUi.TEXT, false);
        tvNotes.setLineSpacing(0f, 1.42f);
        LinearLayout.LayoutParams ntLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        ntLp.topMargin = dp(8);
        notesCard.addView(tvNotes, ntLp);

        TextView notesHint = ui.footnote(t("以上为更新说明摘要，完整内容请打开发布页查看。",
                "Summary of the release notes. Open the release page for the full text."));
        LinearLayout.LayoutParams nhLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        nhLp.topMargin = dp(8);
        notesCard.addView(notesHint, nhLp);

        LinearLayout.LayoutParams ncLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        ncLp.topMargin = dp(10);
        root.addView(notesCard, ncLp);

        // ---- footer
        TextView footer = ui.footnote(t(
                "更新来自 GitHub Releases，安装包校验通过后才会交给系统安装。\n下载的安装包保存在应用缓存目录，新版本首次启动时自动删除。",
                "Updates come from GitHub Releases; packages are verified before the system installer sees them.\nDownloaded packages live in the app cache and are removed automatically when the new version first starts."));
        footer.setLineSpacing(0f, 1.35f);
        LinearLayout.LayoutParams ftLp = new LinearLayout.LayoutParams(MATCH, WRAP);
        ftLp.topMargin = dp(10);
        ftLp.leftMargin = dp(2);
        ftLp.rightMargin = dp(2);
        root.addView(footer, ftLp);

        return root;
    }

    // ------------------------------------------------------------------ state + rendering

    private void showIdle() {
        progressBlock.setVisibility(View.GONE);
        notesCard.setVisibility(View.GONE);
        tvProgress.setText("");
        setStatus(t("检查 DroidExtend 的新版本", "Check for a new DroidExtend release"),
                t("从 GitHub Releases 获取最新发布（含测试版），并与当前安装的版本比较。",
                        "Reads the latest releases from GitHub Releases (prereleases included) and compares them with this installation."),
                ShellUi.TEXT);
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

        tvCurrent.setText(displayVersion());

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

    private void showNotes(String notes) {
        String summary = summarize(notes, MAX_NOTES_CHARS);
        if (summary.isEmpty()) {
            notesCard.setVisibility(View.GONE);
            return;
        }
        tvNotesTitle.setText(t("更新说明", "What's new") + " · v" + available.version);
        tvNotes.setText(summary);
        notesCard.setVisibility(View.VISIBLE);
    }

    // ------------------------------------------------------------------ auto check

    /**
     * Starts the check requested through {@code check_update=true} exactly
     * once, and only after the host has both attached the view and resumed.
     */
    private void maybeAutoCheck() {
        if (autoCheckDone || destroyed || !viewAttached || !resumed) {
            return;
        }
        boolean want = false;
        try {
            Intent intent = host.getIntent();
            want = intent != null && intent.getBooleanExtra(UpdatePrompt.EXTRA_CHECK_UPDATE, false);
            if (want) {
                // Consume the extra so a recreated host does not check again.
                intent.removeExtra(UpdatePrompt.EXTRA_CHECK_UPDATE);
            }
        } catch (Throwable ignored) {
            // No intent: nothing was requested.
        }
        autoCheckDone = true;
        if (!want) {
            return;
        }
        if (!checking && !downloading && !installing && !hasUpdate && available == null) {
            startCheck();
        }
    }

    // ------------------------------------------------------------------ actions

    private void startCheck() {
        if (destroyed || checking || downloading || installing) {
            return;
        }
        checking = true;
        installFailed = false;
        progressBlock.setVisibility(View.GONE);
        tvProgress.setText("");
        setStatus(t("正在检查更新…", "Checking for updates…"),
                t("正在连接 GitHub Releases（api.github.com）…", "Contacting GitHub Releases (api.github.com)…"),
                ShellUi.ACCENT);
        refreshButtons();
        AppUpdater.check(app, new AppUpdater.CheckCallback() {
            @Override
            public void onResult(UpdateResult result) {
                if (destroyed || host.isFinishing() || host.isDestroyed() || !checking) {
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
            setStatus(t("检查更新失败", "Update check failed"), result.error, ShellUi.ERROR);
            refreshButtons();
            return;
        }
        available = result.info;
        hasUpdate = result.newer;
        installFailed = false;
        progressBlock.setVisibility(View.GONE);
        progressBar.setProgress(0);
        tvProgress.setText("");
        if (hasUpdate && available != null) {
            File existing = AppUpdater.apkFileFor(host, available);
            downloadedFile = (existing.isFile() && existing.length() == available.apkSize) ? existing : null;
            String title = t("发现新版本 ", "New version available: ") + "v" + available.version
                    + (available.prerelease ? t("（测试版）", " (prerelease)") : "");
            StringBuilder detail = new StringBuilder();
            detail.append(t("当前 ", "Installed ")).append("v").append(currentName.isEmpty() ? "?" : currentName)
                    .append(t(" → 最新 ", " → latest ")).append("v").append(available.version);
            detail.append("\n").append(t("安装包 ", "Package ")).append(formatSize(available.apkSize));
            if (available.publishedAt != null && available.publishedAt.length() >= 10) {
                detail.append(" · ").append(t("发布于 ", "published ")).append(available.publishedAt, 0, 10);
            }
            detail.append("\n").append(available.sha256.isEmpty()
                    ? t("校验方式：大小、包名/版本、签名（发布信息未提供 SHA-256）",
                            "Verification: size, package/version, signer (no SHA-256 in the release metadata)")
                    : t("校验方式：SHA-256、大小、包名/版本、签名",
                            "Verification: SHA-256, size, package/version, signer"));
            setStatus(title, detail.toString(), ShellUi.ACCENT);
            showNotes(available.notes);
        } else {
            hasUpdate = false;
            downloadedFile = null;
            notesCard.setVisibility(View.GONE);
            String detail = t("最新发布版本为 ", "The latest published release is ") + "v" + available.version
                    + t("，当前版本 ", "; the installed version ") + "v"
                    + (currentName.isEmpty() ? "?" : currentName) + t(" 无需更新。", " is up to date.");
            setStatus(t("已是最新版本", "You're up to date"), detail, ShellUi.TEXT);
        }
        refreshButtons();
    }

    private void onInstallButton() {
        if (destroyed || checking || downloading || installing || available == null || !hasUpdate) {
            return;
        }
        if (downloadedFileUsable()) {
            startInstall();
        } else {
            startDownload();
        }
    }

    private void startDownload() {
        if (destroyed || downloading || checking || installing || !hasUpdate || available == null) {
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
                ShellUi.ACCENT);
        try {
            host.getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        } catch (Throwable ignored) {
            // Cosmetic only.
        }
        refreshButtons();
        AppUpdater.download(app, available, new AppUpdater.DownloadCallback() {
            @Override
            public void onProgress(int percent, long downloaded, long total) {
                if (destroyed || !downloading) {
                    return;
                }
                progressBar.setProgress(percent);
                tvProgress.setText(t("已下载 ", "Downloaded ") + percent + "% · "
                        + formatSize(downloaded) + " / " + formatSize(total));
            }

            @Override
            public void onFinished(File apkFile, String error) {
                if (destroyed || !downloading) {
                    return;
                }
                downloading = false;
                try {
                    host.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                } catch (Throwable ignored) {
                    // Window already gone.
                }
                if (error != null || apkFile == null) {
                    downloadedFile = null;
                    installFailed = false;
                    progressBlock.setVisibility(View.GONE);
                    setStatus(t("下载失败", "Download failed"),
                            error == null ? t("未知错误，请重试。", "Unknown error. Please try again.") : error,
                            ShellUi.ERROR);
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
        if (destroyed) {
            return;
        }
        if (downloadedFile == null || !downloadedFile.isFile() || available == null) {
            downloadedFile = null;
            refreshButtons();
            return;
        }
        installing = true;
        installFailed = false;
        refreshButtons();
        // host is the Activity: AppUpdater.install can start the "install unknown apps"
        // settings screen on it without NEW_TASK, and our onResume() continues afterwards.
        AppUpdater.InstallOutcome outcome = AppUpdater.install(host, downloadedFile, new AppUpdater.InstallListener() {
            @Override
            public void onInstallStatus(int status, String message) {
                if (destroyed || host.isFinishing() || host.isDestroyed()) {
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
                        ShellUi.ACCENT);
                refreshButtons();
                break;
            case AppUpdater.INSTALL_BROWSER_FALLBACK:
                installing = false;
                setStatus(t("已打开浏览器", "Browser opened"),
                        t("Android 7.0 以下不支持应用内安装，已在浏览器打开发布页，请手动下载并安装。",
                                "In-app installation needs Android 7.0 or newer. The release page was opened in a browser; download and install manually."),
                        ShellUi.ACCENT);
                refreshButtons();
                break;
            case AppUpdater.INSTALL_ERROR:
                installing = false;
                installFailed = true;
                setStatus(t("无法启动安装", "Couldn't start installation"), outcome.message, ShellUi.ERROR);
                refreshButtons();
                break;
            case AppUpdater.INSTALL_STARTED:
            default:
                // Wait for InstallListener; STATUS_PENDING_USER_ACTION usually arrives at once.
                setStatus(t("正在打开系统安装程序…", "Opening the system installer…"),
                        t("请稍候。", "One moment."), ShellUi.ACCENT);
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
                    ShellUi.ACCENT);
            refreshButtons();
            return;
        }
        if (status == PackageInstaller.STATUS_SUCCESS) {
            installing = false;
            installFailed = false;
            awaitingPermission = false;
            downloadedFile = null;
            hasUpdate = false;
            available = null;
            progressBlock.setVisibility(View.GONE);
            notesCard.setVisibility(View.GONE);
            setStatus(t("安装成功", "Installed"),
                    t("新版本已安装完成，安装包将在新版本首次启动时自动删除。",
                            "The new version is installed. The downloaded package is removed automatically when it first starts."),
                    ShellUi.ACCENT);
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
        setStatus(t("安装未完成", "Installation not completed"), detail, ShellUi.ERROR);
        refreshButtons();
    }

    private void openReleasePage() {
        String url = AppUpdater.RELEASES_PAGE;
        if (available != null && available.htmlUrl != null && available.htmlUrl.startsWith("https://github.com/")) {
            url = available.htmlUrl;
        }
        final String shownUrl = url;
        try {
            Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
            intent.addCategory(Intent.CATEGORY_BROWSABLE);
            host.startActivity(intent);
        } catch (ActivityNotFoundException e) {
            setStatus(t("无法打开浏览器", "Couldn't open a browser"),
                    t("没有找到可用的浏览器。请手动访问：", "No browser is available. Open this address manually: ") + shownUrl,
                    ShellUi.ERROR);
            refreshButtons();
        } catch (Exception e) {
            setStatus(t("无法打开浏览器", "Couldn't open a browser"),
                    t("打开发布页失败：", "Couldn't open the release page: ") + e.getClass().getSimpleName(),
                    ShellUi.ERROR);
            refreshButtons();
        }
    }
}
