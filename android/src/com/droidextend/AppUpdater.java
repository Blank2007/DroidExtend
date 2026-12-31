package com.droidextend;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.ActivityNotFoundException;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.util.Log;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.MalformedURLException;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.UnknownHostException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicBoolean;

import javax.net.ssl.SSLException;

import org.json.JSONObject;

/**
 * In-app updater for DroidExtend.
 *
 *   check()               GET the GitHub releases list (prereleases included;
 *                         /releases/latest would miss every beta), pick the
 *                         newest non-draft release with a DroidExtend*.apk
 *                         asset, compare its tag with the running versionName.
 *   download()            Fetch the asset to cacheDir/updates/DroidExtend-<ver>.apk
 *                         via a .part file. Verify exact size, SHA-256 (GitHub
 *                         asset "digest", falling back to the checksum table in
 *                         the release notes), archive package name/versionName
 *                         and that the archive is signed by the same certificate
 *                         as the installed app.
 *   install()             API 24+: PackageInstaller session (permission flow for
 *                         API 26+ "install unknown apps"). API 21-23: open the
 *                         release page in a browser. No FileProvider needed.
 *   cleanupOldPackages()  Delete cached APKs whose versionCode is not newer
 *                         than the running app; call on every start.
 *
 * Threading: every public callback is delivered on the main looper. Network
 * and file I/O always run on helper threads. check()/download() never throw
 * on network or verification problems; they report a readable error string.
 */
public final class AppUpdater {

    private AppUpdater() {
    }

    public static final String OWNER = "Blank2007";
    public static final String REPO = "DroidExtend";
    /** List endpoint: includes prereleases, which /releases/latest never returns. */
    public static final String API_RELEASES_URL =
            "https://api.github.com/repos/" + OWNER + "/" + REPO + "/releases?per_page=20";
    public static final String RELEASES_PAGE = UpdateInfo.DEFAULT_RELEASES_PAGE;
    /** A silent (launch-time) check runs at most this often. Manual checks are never throttled. */
    public static final long SILENT_CHECK_INTERVAL_MS = 24L * 60L * 60L * 1000L;
    public static final String ACTION_INSTALL_RESULT = "com.droidextend.action.INSTALL_RESULT";

    /** install() result: PackageInstaller session committed; watch InstallListener. */
    public static final int INSTALL_STARTED = 1;
    /** install() result: the "install unknown apps" settings screen was opened; retry when it returns granted. */
    public static final int INSTALL_NEEDS_PERMISSION = 2;
    /** install() result: API 21-23, the release page was opened in a browser instead. */
    public static final int INSTALL_BROWSER_FALLBACK = 3;
    /** install() result: nothing was started; outcome.message explains why. */
    public static final int INSTALL_ERROR = 4;

    private static final String TAG = "DroidExtendUpdate";
    private static final String PREFS = "droidextend_updater";
    private static final String KEY_LAST_CHECK = "last_update_check_ms";

    // HTTPS only, and only the hosts the update flow legitimately needs.
    // API redirects would be a downgrade/tamper smell, so none are allowlisted.
    private static final String[] API_HOSTS = {"api.github.com"};
    // github.com serves browser_download_url and redirects the asset to a
    // signed objects.githubusercontent.com / release-assets.githubusercontent.com URL.
    private static final String[] ASSET_HOSTS = {
            "github.com",
            "objects.githubusercontent.com",
            "release-assets.githubusercontent.com",
            "github-releases.githubusercontent.com"
    };

    private static final int CONNECT_TIMEOUT_MS = 10000;
    private static final int API_READ_TIMEOUT_MS = 15000;
    private static final int DOWNLOAD_CONNECT_TIMEOUT_MS = 15000;
    private static final int DOWNLOAD_READ_TIMEOUT_MS = 30000;
    private static final long MAX_API_BYTES = 16L * 1024L * 1024L;
    private static final int BUFFER_SIZE = 64 * 1024;
    private static final int MAX_REDIRECTS = 8;

    private static final AtomicBoolean DOWNLOADING = new AtomicBoolean(false);
    private static final Object RECEIVER_LOCK = new Object();
    private static InstallReceiver installReceiver;
    private static Context receiverContext;
    private static volatile InstallListener installListener;

    // ------------------------------------------------------------------ types

    /** Result of check()/maybeCheckSilently(). Always invoked on the main thread. */
    public interface CheckCallback {
        void onResult(UpdateResult result);
    }

    /** Progress and completion of download(). Both callbacks run on the main thread. */
    public interface DownloadCallback {
        void onProgress(int percent, long downloaded, long total);

        /** Exactly one of apkFile (success) and error (failure) is non-null. */
        void onFinished(File apkFile, String error);
    }

    /**
     * Asynchronous PackageInstaller status updates. Runs on the main thread.
     * status is one of PackageInstaller.STATUS_*; message is the system text
     * (possibly empty). A synchronous install() failure is also reported here
     * as (STATUS_FAILURE, readable message) in addition to being returned.
     */
    public interface InstallListener {
        void onInstallStatus(int status, String message);
    }

    /** Return value of install(). */
    public static final class InstallOutcome {
        public final int code;
        public final String message;

        InstallOutcome(int code, String message) {
            this.code = code;
            this.message = message == null ? "" : message;
        }
    }

    private static final class UpdateException extends IOException {
        UpdateException(String message) {
            super(message);
        }
    }

    private static final class UnsafeUrlException extends IOException {
        UnsafeUrlException(String host) {
            super("Refused untrusted URL host: " + host);
        }
    }

    private static final class LimitExceededException extends IOException {
        LimitExceededException() {
            super("response exceeded the size limit");
        }
    }

    private interface ProgressSink {
        void onProgress(int percent, long downloaded, long total);
    }

    // -------------------------------------------------------------- app facts

    private static Context appCtx(Context context) {
        Context app = context.getApplicationContext();
        return app != null ? app : context;
    }

    private static String userAgent(Context context) {
        String v = currentVersionName(context);
        return v.isEmpty() ? "DroidExtend" : "DroidExtend/" + v + " (Android " + Build.VERSION.RELEASE + ")";
    }

    /** Running versionName, or "" when PackageManager can't tell us. */
    public static String currentVersionName(Context context) {
        try {
            PackageInfo pi = context.getPackageManager().getPackageInfo(context.getPackageName(), 0);
            return pi.versionName == null ? "" : pi.versionName;
        } catch (Exception e) {
            return "";
        }
    }

    /** Running versionCode, or 0 when unavailable. */
    public static long currentVersionCode(Context context) {
        try {
            PackageInfo pi = context.getPackageManager().getPackageInfo(context.getPackageName(), 0);
            return versionCodeOf(pi);
        } catch (Exception e) {
            return 0L;
        }
    }

    private static long versionCodeOf(PackageInfo pi) {
        if (Build.VERSION.SDK_INT >= 28) {
            return Api28.longVersionCode(pi);
        }
        return pi.versionCode;
    }

    // ------------------------------------------------------------ check + cache

    /**
     * Manual update check. Never throttled and never silent about failures.
     * The callback is posted to the main thread even for immediate failures.
     */
    public static void check(Context context, final CheckCallback callback) {
        check(context, true, callback);
    }

    /**
     * Update check with an explicit prerelease preference. When
     * {@code includePrereleases} is false, beta releases are ignored (like the
     * PC's "测试版也算上" switch).
     */
    public static void check(Context context, final boolean includePrereleases,
            final CheckCallback callback) {
        final Context app = appCtx(context);
        final String version = currentVersionName(app);
        Thread t = new Thread(new Runnable() {
            @Override
            public void run() {
                final UpdateResult result = fetchCheck(app, version, includePrereleases);
                if (result.ok) {
                    markChecked(app);
                }
                post(new Runnable() {
                    @Override
                    public void run() {
                        if (callback != null) {
                            callback.onResult(result);
                        }
                    }
                });
            }
        }, "dx-update-check");
        t.setDaemon(true);
        t.start();
    }

    /**
     * Launch-time silent check: starts a background check at most once per
     * {@link #SILENT_CHECK_INTERVAL_MS}. Returns true when a check was started
     * (callback will fire later), false when it was skipped as too recent.
     * Call from e.g. MainActivity.onStart after the first frame; the callback
     * usually only needs to show a small "new version" hint.
     */
    public static boolean maybeCheckSilently(Context context, CheckCallback callback) {
        Context app = appCtx(context);
        long now = System.currentTimeMillis();
        long last = lastCheckMillis(app);
        if (last > 0 && now >= last && now - last < SILENT_CHECK_INTERVAL_MS) {
            return false;
        }
        // Stamp before starting so two entry points in one launch can't both fire.
        prefs(app).edit().putLong(KEY_LAST_CHECK, now).apply();
        check(app, callback);
        return true;
    }

    /** Wall-clock time of the last successful (or silently started) check; 0 when never. */
    public static long lastCheckMillis(Context context) {
        return prefs(appCtx(context)).getLong(KEY_LAST_CHECK, 0L);
    }

    private static void markChecked(Context app) {
        prefs(app).edit().putLong(KEY_LAST_CHECK, System.currentTimeMillis()).apply();
    }

    private static SharedPreferences prefs(Context app) {
        return app.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    private static UpdateResult fetchCheck(Context app, String version, boolean includePrereleases) {
        HttpURLConnection conn = null;
        try {
            conn = openGet(API_RELEASES_URL, "application/vnd.github+json", userAgent(app),
                    CONNECT_TIMEOUT_MS, API_READ_TIMEOUT_MS, API_HOSTS);
            int code = conn.getResponseCode();
            if (code != 200) {
                return UpdateResult.failure(httpError(conn, code));
            }
            String body = readAll(conn.getInputStream(), MAX_API_BYTES);
            UpdateResult result = UpdateParser.parseReleases(body, version, includePrereleases);
            if (result.ok) {
                Log.i(TAG, "check: current=" + version + " newer=" + result.newer
                        + " latest=" + (result.info == null ? "<none>" : result.info.version)
                        + " prerelease=" + includePrereleases
                        + " sha256=" + (result.info == null || result.info.sha256.isEmpty() ? "<none>" : "present"));
            } else {
                Log.w(TAG, "check: current=" + version + " failed: " + result.error);
            }
            return result;
        } catch (Exception e) {
            String message = readableError(e);
            Log.w(TAG, "check failed: " + describe(e));
            return UpdateResult.failure(message);
        } finally {
            if (conn != null) {
                conn.disconnect();
            }
        }
    }

    // --------------------------------------------------------------- HTTP plumbing

    private static boolean hostAllowed(URL url, String[] allowedHosts) {
        if (url == null || !"https".equalsIgnoreCase(url.getProtocol()) || url.getUserInfo() != null) {
            return false;
        }
        int port = url.getPort();
        if (port != -1 && port != 443) {
            return false;
        }
        String host = url.getHost();
        if (host == null) {
            return false;
        }
        for (String allowed : allowedHosts) {
            if (allowed.equalsIgnoreCase(host)) {
                return true;
            }
        }
        return false;
    }

    /**
     * GET with explicit, manually followed redirects (HttpURLConnection drops
     * headers and can silently cross hosts on auto-redirect). Every hop is
     * checked against the HTTPS host allowlist before any byte is read.
     */
    private static HttpURLConnection openGet(String url, String accept, String userAgent,
                                             int connectTimeoutMs, int readTimeoutMs,
                                             String[] allowedHosts) throws IOException {
        URL current;
        try {
            current = new URL(url);
        } catch (MalformedURLException e) {
            throw new UnsafeUrlException("malformed");
        }
        for (int hop = 0; hop <= MAX_REDIRECTS; hop++) {
            if (!hostAllowed(current, allowedHosts)) {
                throw new UnsafeUrlException(current.getHost());
            }
            HttpURLConnection conn = (HttpURLConnection) current.openConnection();
            conn.setInstanceFollowRedirects(false);
            conn.setConnectTimeout(connectTimeoutMs);
            conn.setReadTimeout(readTimeoutMs);
            conn.setUseCaches(false);
            conn.setRequestMethod("GET");
            conn.setRequestProperty("User-Agent", userAgent);
            conn.setRequestProperty("Accept", accept);
            // Keep Content-Length meaningful and prevent transparent gzip.
            conn.setRequestProperty("Accept-Encoding", "identity");
            int code = conn.getResponseCode();
            if (code == 301 || code == 302 || code == 303 || code == 307 || code == 308) {
                String location = conn.getHeaderField("Location");
                conn.disconnect();
                if (location == null || location.isEmpty()) {
                    throw new IOException("Redirect without Location");
                }
                try {
                    current = new URL(current, location);
                } catch (MalformedURLException e) {
                    throw new UnsafeUrlException("bad-redirect");
                }
                continue;
            }
            return conn;
        }
        throw new UnsafeUrlException("too-many-redirects");
    }

    /** Read a stream as UTF-8, refusing bodies over {@code maxBytes}; always closes it. */
    private static String readAll(InputStream in, long maxBytes) throws IOException {
        if (in == null) {
            return "";
        }
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buf = new byte[BUFFER_SIZE];
        long total = 0L;
        try {
            int n;
            while ((n = in.read(buf)) != -1) {
                total += n;
                if (total > maxBytes) {
                    throw new LimitExceededException();
                }
                out.write(buf, 0, n);
            }
        } finally {
            try {
                in.close();
            } catch (IOException ignored) {
                // Nothing useful to do while closing a response stream.
            }
        }
        return out.toString("UTF-8");
    }

    private static String httpError(HttpURLConnection conn, int code) {
        // Error body is best-effort only: HttpURLConnection.getErrorStream()
        // declares no checked exception, and readAll's IOException is handled
        // below. (Do not wrap this in `catch (IOException)`: javac rejects it
        // as unreachable.)
        String detail = "";
        InputStream es = conn.getErrorStream();
        if (es != null) {
            String body;
            try {
                body = readAll(es, 32L * 1024L);
            } catch (IOException denied) {
                body = "";
            }
            String trimmed = body.trim();
            if (!trimmed.isEmpty()) {
                try {
                    JSONObject obj = new JSONObject(trimmed);
                    detail = obj.optString("message", "");
                    if (detail.isEmpty()) {
                        detail = obj.optString("error", "");
                    }
                } catch (Exception ignored) {
                    // Not JSON; show the raw text below.
                }
                if (detail.isEmpty()) {
                    detail = trimmed;
                }
            }
        }
        String text = Lang.t("GitHub 返回 HTTP ", "GitHub returned HTTP ") + code;
        if (!detail.isEmpty()) {
            text += ": " + UpdateParser.abbreviate(detail, 200);
        }
        if (code == 403 || code == 429) {
            text += Lang.t("（可能触发了 GitHub API 的访问频率限制，请稍后再试）",
                    " (GitHub API rate limit may have been reached; try again later)");
        }
        return text;
    }

    // ------------------------------------------------------------- error wording

    private static String describe(Throwable t) {
        if (t == null) {
            return "unknown";
        }
        String message = t.getMessage();
        String text = t.getClass().getSimpleName();
        if (message != null && !message.isEmpty()) {
            text += ": " + message;
        }
        return UpdateParser.abbreviate(text, 200);
    }

    /** Readable, already-localized text for any failure thrown inside the updater. */
    private static String readableError(Throwable t) {
        if (t instanceof UpdateException) {
            return t.getMessage();
        }
        if (t instanceof UnsafeUrlException) {
            return Lang.t("更新地址不是受信任的 GitHub HTTPS 地址，已中止。",
                    "The update URL is not a trusted GitHub HTTPS address; aborted.");
        }
        if (t instanceof LimitExceededException) {
            return Lang.t("更新服务器响应异常（内容过大），已中止。",
                    "The update server response was unexpectedly large; aborted.");
        }
        if (t instanceof UnknownHostException) {
            return Lang.t("无法连接 GitHub：请检查网络连接或 hosts 设置。",
                    "Can't reach GitHub: check your network connection or hosts settings.");
        }
        if (t instanceof SocketTimeoutException) {
            return Lang.t("连接 GitHub 超时，请检查网络后重试。",
                    "Connecting to GitHub timed out. Check your network and try again.");
        }
        if (t instanceof SSLException) {
            return Lang.t("与 GitHub 建立安全连接失败，请检查系统时间和网络环境。",
                    "The secure connection to GitHub failed. Check the system time and network.");
        }
        if (t instanceof IOException) {
            return Lang.t("网络错误：", "Network error: ") + describe(t);
        }
        return Lang.t("更新失败：", "Update failed: ") + describe(t);
    }

    private static void post(Runnable runnable) {
        new Handler(Looper.getMainLooper()).post(runnable);
    }

    // ------------------------------------------------------------------ download

    public static File updatesDir(Context context) {
        return new File(appCtx(context).getCacheDir(), "updates");
    }

    /** Final cache location for an update's APK: cacheDir/updates/DroidExtend-<ver>.apk. */
    public static File apkFileFor(Context context, UpdateInfo info) {
        return new File(updatesDir(context), "DroidExtend-" + safeFilePart(info.version) + ".apk");
    }

    private static String safeFilePart(String version) {
        if (version == null) {
            return "unknown";
        }
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < version.length(); i++) {
            char c = version.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9')
                    || c == '.' || c == '-' || c == '_';
            sb.append(ok ? c : '_');
        }
        return sb.length() == 0 ? "unknown" : sb.toString();
    }

    /**
     * Download and verify {@code info}'s APK in the background.
     *
     * A previously downloaded file that still passes every verification is
     * reused without touching the network. Leftover .apk/.part files of other
     * versions in our private updates directory are removed first. On any
     * failure the .part file is deleted and onFinished(null, readableError)
     * is posted. On success onFinished(apkFile, null) is posted.
     */
    public static void download(final Context context, final UpdateInfo info, final DownloadCallback callback) {
        final Context app = appCtx(context);
        if (info == null) {
            deliverDownloadFinished(callback, null,
                    Lang.t("没有可下载的更新。", "There is no update to download."));
            return;
        }
        if (!DOWNLOADING.compareAndSet(false, true)) {
            deliverDownloadFinished(callback, null,
                    Lang.t("已有下载任务正在进行，请稍候。", "A download is already in progress. Please wait."));
            return;
        }
        Thread t = new Thread(new Runnable() {
            @Override
            public void run() {
                File result = null;
                String error = null;
                try {
                    result = downloadBlocking(app, info, new ProgressSink() {
                        @Override
                        public void onProgress(final int percent, final long downloaded, final long total) {
                            if (callback != null) {
                                post(new Runnable() {
                                    @Override
                                    public void run() {
                                        callback.onProgress(percent, downloaded, total);
                                    }
                                });
                            }
                        }
                    });
                } catch (Exception e) {
                    error = readableError(e);
                    Log.w(TAG, "download failed: " + describe(e));
                } finally {
                    DOWNLOADING.set(false);
                }
                final File file = result;
                final String failure = error;
                post(new Runnable() {
                    @Override
                    public void run() {
                        if (callback != null) {
                            callback.onFinished(file, failure);
                        }
                    }
                });
            }
        }, "dx-update-download");
        t.setDaemon(true);
        t.start();
    }

    private static void deliverDownloadFinished(DownloadCallback callback, File file, String error) {
        final DownloadCallback cb = callback;
        final File f = file;
        final String err = error;
        post(new Runnable() {
            @Override
            public void run() {
                if (cb != null) {
                    cb.onFinished(f, err);
                }
            }
        });
    }

    private static void cleanSiblings(File dir, String keepName) {
        File[] files = dir.listFiles();
        if (files == null) {
            return;
        }
        for (File f : files) {
            if (!f.isFile()) {
                continue;
            }
            String name = f.getName();
            if (name.equals(keepName)) {
                continue;
            }
            if (name.endsWith(".apk") || name.endsWith(".part")) {
                //noinspection ResultOfMethodCallIgnored
                f.delete();
            }
        }
    }

    private static File downloadBlocking(Context app, UpdateInfo info, ProgressSink sink) throws IOException {
        if (!isAllowedAssetUrl(info.apkUrl)) {
            throw new UnsafeUrlException("asset");
        }
        if (!isSha256Hex(info.sha256)) {
            throw new UpdateException(Lang.t(
                    "发布信息缺少有效的 SHA-256 校验值，无法验证安装包，已中止下载。",
                    "The release doesn't include a valid SHA-256 checksum, so the package can't be verified; download aborted."));
        }
        if (info.apkSize <= 0L) {
            throw new UpdateException(Lang.t("发布信息缺少安装包大小，无法校验，已中止下载。",
                    "The release doesn't list the package size, so the download can't be verified; aborted."));
        }
        File dir = updatesDir(app);
        if (!dir.isDirectory() && !dir.mkdirs()) {
            throw new UpdateException(Lang.t("无法创建更新缓存目录。", "Couldn't create the update cache directory."));
        }
        File target = apkFileFor(app, info);
        File part = new File(dir, target.getName() + ".part");
        cleanSiblings(dir, target.getName());

        // Coming back after granting the install permission must not re-download.
        if (target.isFile() && target.length() == info.apkSize) {
            String existingProblem = verifyPackage(app, target, info);
            if (existingProblem == null && !info.sha256.equalsIgnoreCase(sha256OfFile(target))) {
                existingProblem = Lang.t(
                        "缓存安装包的 SHA-256 校验值与发布校验值不一致，已删除。",
                        "The cached package's SHA-256 doesn't match the published checksum; it was deleted.");
            }
            if (existingProblem == null) {
                if (sink != null) {
                    sink.onProgress(100, info.apkSize, info.apkSize);
                }
                return target;
            }
            Log.w(TAG, "download: discarding cached " + target.getName() + ": " + existingProblem);
        }
        if (target.exists()) {
            //noinspection ResultOfMethodCallIgnored
            target.delete();
        }

        HttpURLConnection conn = null;
        FileOutputStream fos = null;
        boolean done = false;
        long total = 0L;
        int lastPercent = -1;
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            conn = openGet(info.apkUrl, "application/octet-stream", userAgent(app),
                    DOWNLOAD_CONNECT_TIMEOUT_MS, DOWNLOAD_READ_TIMEOUT_MS, ASSET_HOSTS);
            int code = conn.getResponseCode();
            if (code != 200) {
                throw new UpdateException(httpError(conn, code));
            }
            long declared = parseContentLength(conn.getHeaderField("Content-Length"));
            if (declared >= 0L && declared != info.apkSize) {
                throw new UpdateException(Lang.t(
                        "安装包大小与发布信息不一致（服务器声明 " + declared + " 字节，发布信息为 "
                                + info.apkSize + " 字节），已中止下载。",
                        "The package size doesn't match the release metadata (server says " + declared
                                + " bytes, release says " + info.apkSize + " bytes); download aborted."));
            }
            InputStream in = conn.getInputStream();
            try {
                fos = new FileOutputStream(part);
                byte[] buf = new byte[BUFFER_SIZE];
                int n;
                while ((n = in.read(buf)) != -1) {
                    total += n;
                    if (total > info.apkSize) {
                        throw new UpdateException(Lang.t(
                                "下载内容超过发布信息中的安装包大小（" + info.apkSize + " 字节），已中止。",
                                "The download exceeded the size listed in the release metadata (" + info.apkSize
                                        + " bytes); aborted."));
                    }
                    fos.write(buf, 0, n);
                    digest.update(buf, 0, n);
                    int percent = (int) Math.min(100L, total * 100L / info.apkSize);
                    if (percent != lastPercent) {
                        lastPercent = percent;
                        if (sink != null) {
                            sink.onProgress(percent, total, info.apkSize);
                        }
                    }
                }
                fos.flush();
                try {
                    fos.getFD().sync();
                } catch (IOException ignored) {
                    // Some cache filesystems don't support fsync; the rename below still publishes the file.
                }
            } finally {
                try {
                    in.close();
                } catch (IOException ignored) {
                    // Response stream.
                }
            }
            fos.close();
            fos = null;

            if (total != info.apkSize) {
                throw new UpdateException(Lang.t(
                        "下载不完整：收到 " + total + " 字节，应为 " + info.apkSize + " 字节。请重试。",
                        "The download is incomplete: got " + total + " bytes, expected " + info.apkSize
                                + " bytes. Please try again."));
            }
            String actual = hex(digest.digest());
            if (!info.sha256.equalsIgnoreCase(actual)) {
                throw new UpdateException(Lang.t(
                        "SHA-256 校验失败：下载的安装包与发布校验值不一致，已删除。",
                        "SHA-256 verification failed: the downloaded package doesn't match the published checksum; it was deleted."));
            }
            String archiveProblem = verifyPackage(app, part, info);
            if (archiveProblem != null) {
                throw new UpdateException(archiveProblem);
            }
            if (target.exists() && !target.delete()) {
                throw new UpdateException(Lang.t("无法替换旧的安装包文件。", "Couldn't replace the old package file."));
            }
            if (!part.renameTo(target)) {
                throw new UpdateException(Lang.t("无法保存下载完成的安装包。", "Couldn't save the downloaded package."));
            }
            done = true;
            if (sink != null) {
                sink.onProgress(100, total, info.apkSize);
            }
            Log.i(TAG, "download: saved " + target.getName() + " (" + total + " bytes, sha256 "
                    + "verified)");
            return target;
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new UpdateException(Lang.t("当前系统不支持 SHA-256 校验，无法安全更新。",
                    "This system doesn't provide SHA-256 verification, so updating safely isn't possible."));
        } finally {
            if (fos != null) {
                try {
                    fos.close();
                } catch (IOException ignored) {
                    // Closing a failed write.
                }
            }
            if (conn != null) {
                conn.disconnect();
            }
            if (!done && part.exists()) {
                //noinspection ResultOfMethodCallIgnored
                part.delete();
            }
        }
    }

    private static boolean isAllowedAssetUrl(String url) {
        try {
            return hostAllowed(new URL(url), ASSET_HOSTS);
        } catch (Exception e) {
            return false;
        }
    }

    /** A SHA-256 checksum is only usable when it is exactly 64 hex characters. */
    private static boolean isSha256Hex(String s) {
        return s != null && s.matches("[0-9a-fA-F]{64}");
    }

    /** SHA-256 of a whole file; used when a cached package is reused without a fresh download. */
    private static String sha256OfFile(File file) throws IOException {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            java.io.InputStream in = new java.io.FileInputStream(file);
            try {
                byte[] buf = new byte[64 * 1024];
                int n;
                while ((n = in.read(buf)) > 0) {
                    md.update(buf, 0, n);
                }
            } finally {
                try {
                    in.close();
                } catch (IOException ignored) {
                    // Reading the cached file failed; the caller reports the I/O error.
                }
            }
            return hex(md.digest());
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new UpdateException(Lang.t("当前系统不支持 SHA-256 校验，无法安全更新。",
                    "This system doesn't provide SHA-256 verification, so updating safely isn't possible."));
        }
    }

    private static long parseContentLength(String value) {
        if (value == null) {
            return -1L;
        }
        try {
            return Long.parseLong(value.trim());
        } catch (NumberFormatException e) {
            return -1L;
        }
    }

    /**
     * Archive checks on a downloaded file: valid APK, package name equals our
     * own, versionName equals the release version, and the signing
     * certificate(s) equal the installed app's. Returns null when everything
     * matches, otherwise a readable error.
     */
    private static String verifyPackage(Context app, File apk, UpdateInfo info) {
        PackageManager pm = app.getPackageManager();
        String path = apk.getAbsolutePath();
        PackageInfo archive = null;
        try {
            if (Build.VERSION.SDK_INT >= 28) {
                archive = pm.getPackageArchiveInfo(path, PackageManager.GET_SIGNING_CERTIFICATES);
            } else {
                archive = pm.getPackageArchiveInfo(path, PackageManager.GET_SIGNATURES);
            }
        } catch (Throwable t) {
            Log.w(TAG, "verify: getPackageArchiveInfo failed: " + describe(t));
        }
        if (archive == null) {
            return Lang.t("下载的文件不是有效的安卓安装包，已删除。",
                    "The downloaded file isn't a valid Android package; it was deleted.");
        }
        if (!app.getPackageName().equals(archive.packageName)) {
            return Lang.t("安装包的包名（" + archive.packageName + "）不是 DroidExtend，已拒绝安装。",
                    "The package belongs to " + archive.packageName + ", not DroidExtend; installation refused.");
        }
        String archiveVersion = archive.versionName == null ? "" : archive.versionName;
        if (!UpdateSemver.stripV(archiveVersion).equals(UpdateSemver.stripV(info.version))) {
            return Lang.t("安装包版本（" + archiveVersion + "）与发布信息（" + info.version + "）不一致，已拒绝安装。",
                    "The package version (" + archiveVersion + ") doesn't match the release (" + info.version
                            + "); installation refused.");
        }
        String archiveSigner = signerFingerprint(archive);
        if (archiveSigner.isEmpty()) {
            return Lang.t("无法读取安装包的签名信息，已拒绝安装。",
                    "Couldn't read the package's signing information; installation refused.");
        }
        PackageInfo installed = null;
        try {
            if (Build.VERSION.SDK_INT >= 28) {
                installed = pm.getPackageInfo(app.getPackageName(), PackageManager.GET_SIGNING_CERTIFICATES);
            } else {
                installed = pm.getPackageInfo(app.getPackageName(), PackageManager.GET_SIGNATURES);
            }
        } catch (Exception e) {
            Log.w(TAG, "verify: couldn't read installed signatures: " + describe(e));
        }
        String installedSigner = installed == null ? "" : signerFingerprint(installed);
        if (installedSigner.isEmpty()) {
            return Lang.t("无法读取当前应用的签名信息，已拒绝安装。",
                    "Couldn't read the installed app's signing information; installation refused.");
        }
        if (!archiveSigner.equals(installedSigner)) {
            return Lang.t("安装包签名与当前应用不一致，已拒绝安装。",
                    "The package is signed by a different certificate than the installed app; installation refused.");
        }
        return null;
    }

    /**
     * Order-independent fingerprint of all signers: SHA-256 over the sorted
     * per-certificate SHA-256 values. Works for single or multiple signers.
     */
    private static String signerFingerprint(PackageInfo pi) {
        try {
            Signature[] sigs;
            if (Build.VERSION.SDK_INT >= 28) {
                sigs = Api28.signatures(pi);
            } else {
                sigs = pi.signatures;
            }
            if (sigs == null || sigs.length == 0) {
                return "";
            }
            String[] singles = new String[sigs.length];
            for (int i = 0; i < sigs.length; i++) {
                singles[i] = sha256Hex(sigs[i].toByteArray());
            }
            Arrays.sort(singles);
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            for (String single : singles) {
                md.update(single.getBytes(StandardCharsets.UTF_8));
                md.update((byte) 0);
            }
            return hex(md.digest());
        } catch (Throwable t) {
            Log.w(TAG, "verify: couldn't fingerprint signers: " + describe(t));
            return "";
        }
    }

    private static String sha256Hex(byte[] data) throws java.security.NoSuchAlgorithmException {
        return hex(MessageDigest.getInstance("SHA-256").digest(data));
    }

    static String hex(byte[] bytes) {
        char[] digits = "0123456789abcdef".toCharArray();
        char[] out = new char[bytes.length * 2];
        for (int i = 0; i < bytes.length; i++) {
            int b = bytes[i] & 0xff;
            out[i * 2] = digits[b >>> 4];
            out[i * 2 + 1] = digits[b & 0x0f];
        }
        return new String(out);
    }

    private static final class Api28 {
        private Api28() {
        }

        static long longVersionCode(PackageInfo pi) {
            return pi.getLongVersionCode();
        }

        static Signature[] signatures(PackageInfo pi) {
            android.content.pm.SigningInfo info = pi.signingInfo;
            return info == null ? null : info.getApkContentsSigners();
        }
    }

    // -------------------------------------------------------------------- install

    /** True when this process may use PackageInstaller (always true below API 26). */
    public static boolean canInstallPackages(Context context) {
        if (Build.VERSION.SDK_INT < 26) {
            return true;
        }
        try {
            return context.getPackageManager().canRequestPackageInstalls();
        } catch (Exception e) {
            return false;
        }
    }

    /**
     * Hand an already downloaded APK to the system installer.
     *
     * API 24+: creates a PackageInstaller session, streams the file into it,
     * fsyncs and commits with a broadcast PendingIntent. api 26+ without
     * "install unknown apps" first opens the per-app settings screen and
     * returns INSTALL_NEEDS_PERMISSION. API 21-23: opens the release page in
     * a browser and returns INSTALL_BROWSER_FALLBACK.
     *
     * The listener (if non-null) is kept until the next install() or
     * clearInstallListener(); its receiver is registered once with the
     * application context and stays registered so that the system's
     * confirmation screen still opens if the calling Activity goes away.
     */
    public static InstallOutcome install(Context context, File apkFile, InstallListener listener) {
        final Context app = appCtx(context);
        if (apkFile == null || !apkFile.isFile() || apkFile.length() <= 0L) {
            String msg = Lang.t("安装包文件不存在，请重新下载。", "The package file is missing. Please download it again.");
            notifyListener(listener, PackageInstaller.STATUS_FAILURE, msg);
            return new InstallOutcome(INSTALL_ERROR, msg);
        }
        if (Build.VERSION.SDK_INT < 24) {
            Intent browser = new Intent(Intent.ACTION_VIEW, Uri.parse(RELEASES_PAGE));
            browser.addCategory(Intent.CATEGORY_BROWSABLE);
            if (!(context instanceof Activity)) {
                browser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            }
            try {
                context.startActivity(browser);
            } catch (ActivityNotFoundException e) {
                String msg = Lang.t("没有找到可用的浏览器，请手动打开发布页下载安装包。",
                        "No browser is available. Open the release page manually to download the package.");
                notifyListener(listener, PackageInstaller.STATUS_FAILURE, msg);
                return new InstallOutcome(INSTALL_ERROR, msg);
            }
            return new InstallOutcome(INSTALL_BROWSER_FALLBACK, "");
        }
        if (Build.VERSION.SDK_INT >= 26 && !canInstallPackages(context)) {
            Intent grant = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + context.getPackageName()));
            if (!(context instanceof Activity)) {
                grant.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            }
            try {
                context.startActivity(grant);
            } catch (ActivityNotFoundException e) {
                String msg = Lang.t("无法打开「安装未知应用」设置页面，请在系统设置中手动授权后重试。",
                        "Couldn't open the \"Install unknown apps\" settings screen. Grant the permission manually and try again.");
                notifyListener(listener, PackageInstaller.STATUS_FAILURE, msg);
                return new InstallOutcome(INSTALL_ERROR, msg);
            }
            return new InstallOutcome(INSTALL_NEEDS_PERMISSION, "");
        }

        PackageInstaller installer = app.getPackageManager().getPackageInstaller();
        int sessionId = -1;
        PackageInstaller.Session session = null;
        boolean committed = false;
        try {
            PackageInstaller.SessionParams params =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            params.setAppPackageName(app.getPackageName());
            params.setSize(apkFile.length());
            sessionId = installer.createSession(params);
            session = installer.openSession(sessionId);
            long length = apkFile.length();
            long written = 0L;
            FileInputStream in = new FileInputStream(apkFile);
            try {
                OutputStream out = session.openWrite("base.apk", 0L, length);
                try {
                    byte[] buf = new byte[BUFFER_SIZE];
                    int n;
                    while ((n = in.read(buf)) != -1) {
                        out.write(buf, 0, n);
                        written += n;
                    }
                    out.flush();
                    session.fsync(out);
                } finally {
                    try {
                        out.close();
                    } catch (IOException ignored) {
                        // Closing the session stream; commit below decides success.
                    }
                }
            } finally {
                try {
                    in.close();
                } catch (IOException ignored) {
                    // Source file.
                }
            }
            if (written != length) {
                throw new IOException("Short session write: " + written + " of " + length + " bytes");
            }
            synchronized (RECEIVER_LOCK) {
                installListener = listener;
                ensureReceiverLocked(app);
            }
            Intent intent = new Intent(ACTION_INSTALL_RESULT).setPackage(app.getPackageName());
            // Mutable: the system installer fills in EXTRA_INTENT with the confirmation activity.
            PendingIntent pending = PendingIntent.getBroadcast(app, sessionId, intent,
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE);
            session.commit(pending.getIntentSender());
            committed = true;
            Log.i(TAG, "install: session " + sessionId + " committed for " + apkFile.getName()
                    + " (" + length + " bytes)");
            return new InstallOutcome(INSTALL_STARTED, "");
        } catch (Exception e) {
            String msg = Lang.t("无法启动系统安装程序：", "Couldn't start the system installer: ") + describe(e);
            Log.w(TAG, "install: failed: " + describe(e));
            if (!committed && sessionId >= 0) {
                try {
                    installer.abandonSession(sessionId);
                } catch (Exception ignored) {
                    // Session may already be gone.
                }
            }
            notifyListener(listener, PackageInstaller.STATUS_FAILURE, msg);
            return new InstallOutcome(INSTALL_ERROR, msg);
        } finally {
            if (session != null) {
                try {
                    session.close();
                } catch (Exception ignored) {
                    // Session object release only.
                }
            }
        }
    }

    /**
     * Drop the Activity-facing listener (call from Activity.onDestroy). The
     * broadcast receiver itself stays registered with the application context
     * so a pending system confirmation still gets launched.
     */
    public static void clearInstallListener() {
        synchronized (RECEIVER_LOCK) {
            installListener = null;
        }
    }

    private static void ensureReceiverLocked(Context app) {
        if (installReceiver != null) {
            return;
        }
        InstallReceiver receiver = new InstallReceiver();
        IntentFilter filter = new IntentFilter(ACTION_INSTALL_RESULT);
        if (Build.VERSION.SDK_INT >= 33) {
            app.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            app.registerReceiver(receiver, filter);
        }
        installReceiver = receiver;
        receiverContext = app;
    }

    private static void notifyListener(InstallListener direct, int status, String message) {
        if (direct != null) {
            direct.onInstallStatus(status, message == null ? "" : message);
        }
    }

    /**
     * Receives the PackageInstaller session result. Dynamic only (no manifest
     * entry): the PendingIntent is an explicit broadcast to our own package.
     */
    public static final class InstallReceiver extends BroadcastReceiver {
        @Override
        public void onReceive(Context context, Intent intent) {
            if (intent == null) {
                return;
            }
            int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
            String message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
            if (message == null) {
                message = "";
            }
            if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                Intent confirm = null;
                try {
                    confirm = (Intent) intent.getParcelableExtra(Intent.EXTRA_INTENT);
                } catch (Throwable ignored) {
                    // Treated as a failure below.
                }
                if (confirm != null) {
                    confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    try {
                        context.startActivity(confirm);
                    } catch (Exception e) {
                        InstallListener l = installListener;
                        if (l != null) {
                            l.onInstallStatus(PackageInstaller.STATUS_FAILURE,
                                    Lang.t("无法打开系统安装确认界面：", "Couldn't open the system install confirmation: ")
                                            + describe(e));
                        }
                        return;
                    }
                } else {
                    InstallListener l = installListener;
                    if (l != null) {
                        l.onInstallStatus(PackageInstaller.STATUS_FAILURE,
                                Lang.t("系统没有返回安装确认界面，请重试。",
                                        "The system didn't return an install confirmation screen; please try again."));
                    }
                    return;
                }
            }
            InstallListener listener = installListener;
            if (listener != null) {
                listener.onInstallStatus(status, message);
            }
        }
    }

    // -------------------------------------------------------------------- cleanup

    /**
     * Delete cached update packages that are no longer useful: every .part
     * leftover, and every DroidExtend-*.apk whose archive versionCode is not
     * greater than the running app's versionCode (also unreadable/foreign
     * files). Returns the number of files removed. Safe to call on every
     * start (e.g. MainActivity.onCreate / UpdatePane construction); it does
     * only a few file operations and never throws.
     */
    public static int cleanupOldPackages(Context context) {
        final Context app = appCtx(context);
        int removed = 0;
        try {
            File dir = updatesDir(app);
            File[] files = dir.listFiles();
            if (files == null) {
                return 0;
            }
            long currentCode = currentVersionCode(app);
            String pkg = app.getPackageName();
            PackageManager pm = app.getPackageManager();
            for (File f : files) {
                if (!f.isFile()) {
                    continue;
                }
                String name = f.getName();
                boolean apk = name.endsWith(".apk");
                if (!apk && !name.endsWith(".part")) {
                    continue;
                }
                boolean old = true;
                if (apk) {
                    PackageInfo archive = null;
                    try {
                        archive = pm.getPackageArchiveInfo(f.getAbsolutePath(), 0);
                    } catch (Throwable ignored) {
                        // Unreadable archive counts as garbage.
                    }
                    if (archive != null && pkg.equals(archive.packageName)) {
                        old = versionCodeOf(archive) <= currentCode;
                    }
                }
                if (old && f.delete()) {
                    removed++;
                }
            }
            if (removed > 0) {
                Log.i(TAG, "cleanup: removed " + removed + " obsolete update file(s) from " + dir);
            }
        } catch (Throwable t) {
            Log.w(TAG, "cleanup failed: " + describe(t));
        }
        return removed;
    }
}
