package com.droidextend;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.DialogInterface;
import android.content.Intent;
import android.os.SystemClock;

/**
 * Automatic version checks: on launch and whenever a PC connects (USB cable or
 * wireless LAN).
 *
 * <p>{@link #onLaunch(Activity)} is called by MainActivity.onCreate and
 * {@link #onConnected(Activity)} when a session starts streaming.  When the
 * user allows automatic update checks ({@link Prefs#autoCheckUpdate()}, on by
 * default), GitHub Releases is asked in the background (through
 * {@link AppUpdater#check}).  Launch checks are limited to one per ten minutes
 * so recreated activities do not query twice; every connection is checked.
 * If a newer version exists the user is asked once with a small dialog:
 *
 * <pre>
 *   发现新版本 v3.5.0
 *   当前版本 v3.4.0，新版本 v3.5.0 已经可以更新。
 *                          [暂不更新]  [去更新]
 * </pre>
 *
 * <p>"去更新" opens the "About" page of Settings with {@code check_update=true};
 * the inline {@link UpdatePane} there checks again, shows the release notes
 * and offers download + install.  Nothing is downloaded or installed without
 * the user tapping through.  "暂不更新" simply closes the dialog; the next
 * connection may ask again.
 *
 * <p>No update, a network failure or a malformed answer stays silent: at most
 * one AppLog line is written for a failure.  Turning automatic checks off in
 * Settings silences this class completely; the manual check in Settings keeps
 * working.
 */
public final class UpdatePrompt {

    /** Intent extra read by SettingsActivity (select the About page) and UpdatePane (auto check). */
    public static final String EXTRA_PAGE = "page";
    public static final String EXTRA_CHECK_UPDATE = "check_update";
    public static final String PAGE_ABOUT = "about";

    private static final String TAG = "update";
    /** One automatic launch check per process per ten minutes. */
    static final UpdateThrottle LAUNCH_THROTTLE = new UpdateThrottle();

    private static AlertDialog showing;

    private UpdatePrompt() {
    }

    /**
     * Called on the main thread when the app starts (MainActivity.onCreate).
     * Recreated activities — switching the link, configuration changes — must
     * not ask GitHub again, so this entry point is throttled; a real connection
     * always goes through {@link #onConnected(Activity)} instead.
     */
    public static void onLaunch(final Activity activity) {
        if (!LAUNCH_THROTTLE.tryStart(SystemClock.elapsedRealtime())) {
            return;
        }
        check(activity);
    }

    /**
     * Called on the main thread when a cast session has just connected.
     * Never throws and never blocks: the network request runs on AppUpdater's
     * worker thread and the optional dialog is shown on the main thread.
     * Every connection is checked, even right after a launch check.
     */
    public static void onConnected(final Activity activity) {
        check(activity);
    }

    private static void check(final Activity activity) {
        if (activity == null || activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        if (!new Prefs(activity).autoCheckUpdate()) {
            return;
        }
        final android.content.Context app = activity.getApplicationContext();
        try {
            AppUpdater.check(app, new AppUpdater.CheckCallback() {
                @Override
                public void onResult(final UpdateResult result) {
                    if (result == null || !result.ok) {
                        AppLog.i(TAG + " 连接时自动检查更新失败，已忽略："
                                + (result == null ? "?" : result.error));
                        return;
                    }
                    if (!result.newer || result.info == null) {
                        return;
                    }
                    // The user may have switched automatic checks off while the request was in flight.
                    if (!new Prefs(app).autoCheckUpdate()) {
                        return;
                    }
                    final UpdateInfo info = result.info;
                    final String current = AppUpdater.currentVersionName(app);
                    // AppUpdater already posts to the main looper; runOnUiThread keeps this
                    // correct even if that ever changes.
                    activity.runOnUiThread(new Runnable() {
                        @Override
                        public void run() {
                            if (activity.isFinishing() || activity.isDestroyed()) {
                                return;
                            }
                            showPrompt(activity, info, current);
                        }
                    });
                }
            });
        } catch (Throwable t) {
            AppLog.w(TAG + " 连接时自动检查更新无法启动", t);
        }
    }

    private static String t(String zh, String en) {
        return Lang.t(zh, en);
    }

    private static void showPrompt(final Activity activity, final UpdateInfo info, String currentName) {
        try {
            if (showing != null) {
                try {
                    showing.dismiss();
                } catch (Throwable ignored) {
                    // Already gone with its window.
                }
                showing = null;
            }
            final String version = "v" + info.version;
            final String current = "v" + (currentName == null || currentName.isEmpty() ? "?" : currentName);
            AlertDialog dialog = new AlertDialog.Builder(activity)
                    .setTitle(t("发现新版本 ", "New version available: ") + version)
                    .setMessage(t("当前版本 " + current + "，新版本 " + version + " 已经可以更新。",
                            "You have " + current + ". Version " + version + " is available to update to."))
                    .setNegativeButton(t("暂不更新", "Not now"), null)
                    .setPositiveButton(t("去更新", "Update"), new DialogInterface.OnClickListener() {
                        @Override
                        public void onClick(DialogInterface d, int which) {
                            openUpdatePanel(activity);
                        }
                    })
                    .setOnDismissListener(new DialogInterface.OnDismissListener() {
                        @Override
                        public void onDismiss(DialogInterface d) {
                            if (showing == d) {
                                showing = null;
                            }
                        }
                    })
                    .create();
            showing = dialog;
            dialog.show();
        } catch (Throwable t) {
            // A dialog that cannot be shown must never take the cast session down.
            AppLog.w(TAG + " 无法显示更新提示", t);
        }
    }

    /** Opens Settings on the About page and asks the inline update pane to check at once. */
    private static void openUpdatePanel(Activity activity) {
        try {
            Intent i = new Intent(activity, SettingsActivity.class);
            i.putExtra(EXTRA_PAGE, PAGE_ABOUT);
            i.putExtra(EXTRA_CHECK_UPDATE, true);
            activity.startActivity(i);
        } catch (Throwable t) {
            AppLog.w(TAG + " 无法打开设置页的更新面板", t);
        }
    }
}
