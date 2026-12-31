package com.droidextend

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.view.Display
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.WindowManager
import androidx.activity.ComponentActivity
import java.io.File
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt

/**
 * Compose 界面的控制器：把偏好设置、局域网、投屏会话、触摸输入与更新检查
 * 接到 DxState 上。界面只调用这里的方法，不直接碰 Java 网络类。
 */
class DxController(private val activity: ComponentActivity, val state: DxState) {

    private val app: Context = activity.applicationContext
    private val prefs = Prefs(activity)
    private val main = Handler(Looper.getMainLooper())
    private val lan = LanClient.get(activity)
    private val decoder = VideoDecoder()

    private var client: StreamClient? = null
    private var input: InputClient? = null
    private var wakeLock: PowerManager.WakeLock? = null

    private var started = false
    private var ended = false
    private var surfaceReady = false
    private var touchSecret = ""
    private var streamFps = 0
    private var videoWidth = 0
    private var wasStreaming = false
    private var everConnected = false
    private var wireless = false
    private var sessionPcId: String? = null
    private var linkLost = false
    private var reconnectLeft = 0
    private var reconnectTimedOut = false
    private var autoExitScheduled = false
    private var privacyAsking = false
    private var viewWidth = 0
    private var viewHeight = 0

    private var lastLaunchCheck = 0L
    private var pendingInfo: UpdateInfo? = null
    private var updateBusy = false
    private var updatePromptedVersion = ""
    private var updateWaitingPermission = false
    private var downloadedFile: File? = null

    private val autoExitRunnable = Runnable {
        if (ended) return@Runnable
        autoExitScheduled = false
        AppLog.i("auto  连接断开 5 秒，自动退出")
        activity.finish()
    }

    private val reconnectTicker = object : Runnable {
        override fun run() {
            if (ended || reconnectLeft <= 0) return
            reconnectLeft -= 1
            state.reconnectSeconds = reconnectLeft
            if (reconnectLeft <= 0) {
                AppLog.i("net  等待重连超时，停止重试")
                // 宽限期已经结束：停掉还在后台反复重试的 StreamClient，
                // 界面保持「已断开连接」，按设置决定是否自动退出。
                reconnectTimedOut = true
                stopSession()
                refreshCastState()
                scheduleAutoExit()
            } else {
                main.postDelayed(this, 1000)
            }
        }
    }

    private val lanListener = LanClient.Listener { refreshLan() }

    private val screenReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            when (intent?.action) {
                Intent.ACTION_SCREEN_OFF -> input?.notice(InputClient.SCREEN_OFF)
                Intent.ACTION_SCREEN_ON -> input?.notice(InputClient.SCREEN_ON)
            }
        }
    }

    // ---------------------------------------------------------------- lifecycle

    fun onCreate() {
        AppLog.init(activity)
        AppLog.setEnabled(prefs.logging())
        // 启动时清掉以前下载过、已经用不上的更新安装包（比当前版本新的会留着）。
        Thread({ AppUpdater.cleanupOldPackages(app) }, "dx-update-cleanup").start()
        state.appVersion = AppUpdater.currentVersionName(activity) ?: ""
        loadPrefs()

        decoder.setSink(object : VideoDecoder.Sink {
            override fun onEvent(msg: String) {
                client?.note(msg)
            }

            override fun onNeedKeyframe() {
                client?.requestKeyframe()
            }
        })

        val pm = activity.getSystemService(Context.POWER_SERVICE) as PowerManager
        wakeLock = pm.newWakeLock(PowerManager.SCREEN_DIM_WAKE_LOCK, "droidextend:stream")
        wakeLock?.setReferenceCounted(false)

        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF)
            addAction(Intent.ACTION_SCREEN_ON)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            activity.registerReceiver(screenReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            activity.registerReceiver(screenReceiver, filter)
        }

        lan.addListener(lanListener)
        lan.start()
        refreshLan()
        handleLinkIntent(activity.intent)

        AppLog.i(
            "main  启动 v${state.appVersion} link=${state.linkMode.label} fill=${state.fillScreen} " +
                "hud=${state.showHud} autoExit=${state.autoExit} lan=${state.lanPort}",
        )
        maybeCheckUpdateOnLaunch()
    }

    fun onResume() {
        state.fillScreen = prefs.fill()
        state.portrait = activity.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT
        applyOrientation()
        refreshLan()
        syncTouchSecretFromPrefs()
        maybeRetryUpdateInstall()
        startSessionIfPossible()
    }

    fun onPause() {
        if (activity.isFinishing) stopSession()
    }

    /** singleTask：电脑用 `am start --es dd_link usb` 再次拉起时走这里。 */
    fun onNewIntent(intent: Intent?) {
        handleLinkIntent(intent)
    }

    /** 电脑在 USB 启动流程里带的「请用有线连接」请求；无线方向走 LAN 的 connect_req。 */
    private fun handleLinkIntent(intent: Intent?) {
        val req = intent?.getStringExtra(EXTRA_LINK_REQUEST) ?: return
        if (req == LINK_REQUEST_USB) {
            AppLog.i("link  电脑通过 USB 请求连接，当前 ${state.linkMode.label}")
            promptLinkSwitch(LinkMode.Usb, "", "")
        }
    }

    fun onDestroy() {
        ended = true
        cancelAutoExit()
        main.removeCallbacks(reconnectTicker)
        main.removeCallbacksAndMessages(null)
        try {
            activity.unregisterReceiver(screenReceiver)
        } catch (_: Exception) {
        }
        stopSession()
        lan.removeListener(lanListener)
        if (activity.isFinishing) lan.stop()
        state.updatePrompt = null
        state.privacyPrompt = false
    }

    fun onConfigurationChanged() {
        state.portrait = activity.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT
        state.fillScreen = prefs.fill()
        client?.setPortrait(portraitNow())
        if (streamFps > 0) requestFrameRate(streamFps)
        AppLog.i("config  portrait=${state.portrait} fill=${state.fillScreen}")
    }

    // ---------------------------------------------------------------- prefs → state

    private fun loadPrefs() {
        state.anim = prefs.anim()
        state.autoExit = prefs.autoExit()
        state.gearSize = prefs.gearSize().coerceIn(0, 3)
        state.gearLocked = prefs.gearLocked()
        state.gearCustom = prefs.gearCustom()
        state.gearX = prefs.gearX()
        state.gearY = prefs.gearY()

        state.showHud = prefs.showHud()
        val items = prefs.hudItems()
        state.hudRes = items[Prefs.HUD_RESOLUTION]
        state.hudBitrate = items[Prefs.HUD_BITRATE]
        state.hudLatency = items[Prefs.HUD_LATENCY]
        state.hudEncoder = items[Prefs.HUD_ENCODER]
        state.hudFontSize = prefs.hudFont()
        state.hudPosition = prefs.hudPosition()
        state.hudX = prefs.hudX()
        state.hudY = prefs.hudY()
        state.hudAlign = prefs.hudAlign()
        state.hudAlpha = prefs.hudAlpha()
        state.hudDot = prefs.hudDot()

        state.touchSecret = canonicalSecret(prefs.touchSecret()) ?: ""
        state.logToFile = prefs.logging()
        state.autoCheckUpdate = prefs.autoCheckUpdate()
        state.checkPrerelease = prefs.checkPrerelease()
        state.linkMode = if (prefs.linkMode() == Prefs.LINK_WIFI) LinkMode.Wifi else LinkMode.Usb
        state.orientation = when (prefs.orientation()) {
            "landscape" -> 1
            "portrait" -> 2
            else -> 0
        }
        state.fillScreen = prefs.fill()
        state.portrait = activity.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT
        refreshLog()
    }

    // ---------------------------------------------------------------- 通用

    fun setAnim(on: Boolean) {
        state.anim = on
        prefs.set(Prefs.ANIM, on)
    }

    fun setAutoExit(on: Boolean) {
        state.autoExit = on
        prefs.set(Prefs.AUTO_EXIT, on)
    }

    fun setGearSize(level: Int) {
        val v = level.coerceIn(0, 3)
        state.gearSize = v
        prefs.setGearSize(v)
    }

    fun setGearLocked(locked: Boolean) {
        state.gearLocked = locked
        prefs.setGearLocked(locked)
    }

    fun setGearAnchor(x: Float, y: Float) {
        state.gearCustom = true
        state.gearX = x.coerceIn(0f, 1f)
        state.gearY = y.coerceIn(0f, 1f)
    }

    fun commitGearAnchor() {
        prefs.setGearCustom(true)
        prefs.setGear(state.gearX, state.gearY)
    }

    fun resetGear() {
        state.gearCustom = false
        state.gearX = 0.5f
        state.gearY = 0.5f
        prefs.setGearCustom(false)
        prefs.setGear(1f, 0f)
    }

    // ---------------------------------------------------------------- 状态浮窗

    fun setShowHud(on: Boolean) {
        state.showHud = on
        prefs.set(Prefs.SHOW_HUD, on)
    }

    fun setHudItem(item: Int, on: Boolean) {
        when (item) {
            Prefs.HUD_RESOLUTION -> state.hudRes = on
            Prefs.HUD_BITRATE -> state.hudBitrate = on
            Prefs.HUD_LATENCY -> state.hudLatency = on
            Prefs.HUD_ENCODER -> state.hudEncoder = on
        }
        prefs.setHudItem(item, on)
    }

    fun setHudFont(v: Float) {
        state.hudFontSize = v
        prefs.setHudFont(v)
    }

    fun setHudPosition(i: Int) {
        state.hudPosition = i
        prefs.setHudPosition(i)
    }

    fun setHudAnchor(x: Float, y: Float) {
        state.hudX = x.coerceIn(0f, 1f)
        state.hudY = y.coerceIn(0f, 1f)
        prefs.setHudAnchor(state.hudX, state.hudY)
    }

    fun setHudAlign(i: Int) {
        state.hudAlign = i
        prefs.setHudAlign(i)
    }

    fun setHudAlpha(v: Float) {
        state.hudAlpha = v
        prefs.setHudAlpha(v)
    }

    fun setHudDot(on: Boolean) {
        state.hudDot = on
        prefs.setHudDot(on)
    }

    // ---------------------------------------------------------------- 触摸密钥

    private fun canonicalSecret(text: String?): String? {
        if (text.isNullOrBlank()) return null
        val bytes = TouchAuth.parseSecret(text.trim()) ?: return null
        return TouchAuth.formatSecret(bytes)
    }

    private fun syncTouchSecretFromPrefs() {
        val stored = canonicalSecret(prefs.touchSecret()) ?: ""
        if (state.touchSecret.isBlank() && stored.isNotEmpty()) state.touchSecret = stored
    }

    /** 返回是否保存成功。 */
    fun saveTouchSecret(text: String): Boolean {
        val canonical = canonicalSecret(text) ?: return false
        prefs.setTouchSecret(canonical)
        state.touchSecret = canonical
        touchSecret = canonical
        input?.setSecret(canonical)
        AppLog.i("auth  触摸认证密钥已设置 fp=${TouchAuth.fingerprint(TouchAuth.parseSecret(canonical))}")
        return true
    }

    fun clearTouchSecret() {
        prefs.setTouchSecret("")
        state.touchSecret = ""
        touchSecret = ""
        input?.setSecret("")
        AppLog.i("auth  触摸认证密钥已清除")
    }

    // ---------------------------------------------------------------- 后台与日志

    fun setLogging(on: Boolean) {
        state.logToFile = on
        prefs.set(Prefs.LOGGING, on)
        AppLog.setEnabled(on)
        // 开关自己也会写一行标记；等它落盘再读，界面才不会落后一拍。
        AppLog.flush()
        refreshLog()
    }

    fun clearLog() {
        AppLog.clear()
        AppLog.flush()
        refreshLog()
    }

    fun refreshLog() {
        val path = AppLog.path() ?: ""
        val lines = try {
            val f = File(path)
            if (f.exists()) f.readLines().takeLast(400) else emptyList()
        } catch (_: Exception) {
            emptyList()
        }
        // 日志页每秒都会刷新一次；内容没变就别去动状态，免得白白重组界面。
        if (lines != state.logLines) state.logLines = lines
    }

    fun openAutostart() {
        try {
            val intent = KeepAlive.autostartIntent(activity)
            if (intent != null) activity.startActivity(intent) else openBatterySettings()
        } catch (e: Exception) {
            AppLog.w("keepalive  打开自启动设置失败", e)
        }
    }

    fun openBatterySettings() {
        try {
            val intent = KeepAlive.batteryIntent(activity)
            if (intent != null) activity.startActivity(intent)
        } catch (e: Exception) {
            AppLog.w("keepalive  打开电池设置失败", e)
        }
    }

    // ---------------------------------------------------------------- 更新

    fun setAutoCheckUpdate(on: Boolean) {
        state.autoCheckUpdate = on
        prefs.setAutoCheckUpdate(on)
    }

    fun setCheckPrerelease(on: Boolean) {
        state.checkPrerelease = on
        prefs.setCheckPrerelease(on)
    }

    private fun maybeCheckUpdateOnLaunch() {
        val now = SystemClock.elapsedRealtime()
        if (now - lastLaunchCheck < LAUNCH_CHECK_INTERVAL_MS) return
        lastLaunchCheck = now
        checkUpdate(manual = false)
    }

    /** 连接成功（streaming 边沿）后检查一次；同一版本不会重复弹窗。 */
    private fun maybeCheckUpdateOnConnect() {
        if (!state.autoCheckUpdate) return
        checkUpdate(manual = false)
    }

    fun checkUpdate(manual: Boolean) {
        if (updateBusy) return
        if (!manual && !state.autoCheckUpdate) return
        updateBusy = true
        if (manual) {
            state.updatePhase = 1
            state.updateMessage = ""
        }
        AppLog.i("update  检查更新（${if (manual) "手动" else "自动"}）")
        AppUpdater.check(app, state.checkPrerelease) { result ->
            updateBusy = false
            if (result == null) return@check
            if (!result.ok) {
                AppLog.i("update  检查更新失败：${result.error}")
                if (manual) {
                    state.updatePhase = 5
                    state.updateMessage = result.error ?: "检查更新失败"
                }
                return@check
            }
            if (!result.newer || result.info == null) {
                AppLog.i("update  已是最新版本 v${state.appVersion}")
                if (manual) {
                    state.updatePhase = 0
                    state.updateMessage = "已是最新版本"
                }
                return@check
            }
            val info = result.info
            if (!manual && !state.autoCheckUpdate) return@check
            pendingInfo = info
            state.updateTitle = "v${info.version}"
            state.updateDetail = "当前版本 v${state.appVersion}，新版本 v${info.version} 已经可以更新。"
            state.updateNotes = info.notes ?: ""
            state.updateMeta = "安装包 ${formatSize(info.apkSize)}" +
                (if (info.publishedAt.isNullOrBlank()) "" else " · ${info.publishedAt.take(10)}")
            state.updateProgress = 0f
            if (manual) {
                state.updatePhase = 2
                state.updateMessage = ""
            } else {
                state.updatePhase = 2
                showUpdatePrompt(info)
            }
        }
    }

    private fun formatSize(bytes: Long): String {
        if (bytes <= 0) return "未知大小"
        val mb = bytes / (1024.0 * 1024.0)
        return if (mb >= 1) String.format(java.util.Locale.US, "%.1f MB", mb) else "${bytes / 1024} KB"
    }

    private fun showUpdatePrompt(info: UpdateInfo) {
        if (activity.isFinishing || activity.isDestroyed) return
        if (updatePromptedVersion == info.version) return
        updatePromptedVersion = info.version
        state.updatePrompt = info
    }

    fun dismissUpdatePrompt() {
        state.updatePrompt = null
    }

    fun acceptUpdatePrompt() {
        state.updatePrompt = null
        openUpdatePanel()
    }

    private fun openUpdatePanel() {
        state.screen = Screen.Settings
        state.settingsTab = SettingsTab.About
        state.licencesOpen = false
    }

    fun downloadUpdate() {
        val info = pendingInfo ?: return
        if (updateBusy) return
        updateBusy = true
        state.updatePhase = 3
        state.updateProgress = 0f
        state.updateMessage = ""
        AppUpdater.download(app, info, object : AppUpdater.DownloadCallback {
            override fun onProgress(percent: Int, downloaded: Long, total: Long) {
                main.post {
                    state.updateProgress = (percent / 100f).coerceIn(0f, 1f)
                }
            }

            override fun onFinished(apkFile: File?, error: String?) {
                updateBusy = false
                main.post {
                    if (error != null || apkFile == null) {
                        state.updatePhase = 5
                        state.updateMessage = error ?: "下载失败"
                        AppLog.i("update  下载失败：${error ?: "unknown"}")
                    } else {
                        downloadedFile = apkFile
                        state.updateProgress = 1f
                        state.updatePhase = 4
                        state.updateMessage = "下载完成 · 安装包校验通过"
                        AppLog.i("update  下载完成：${apkFile.absolutePath}")
                    }
                }
            }
        })
    }

    fun installUpdate() {
        val file = downloadedFile ?: return
        if (updateBusy) return
        updateBusy = true
        state.updateMessage = "正在准备安装…"
        val outcome = AppUpdater.install(activity, file) { status, message ->
            main.post { onInstallStatus(status, message) }
        }
        when (outcome.code) {
            AppUpdater.INSTALL_STARTED -> {
                updateBusy = false
                state.updateMessage = "正在安装…"
            }
            AppUpdater.INSTALL_NEEDS_PERMISSION -> {
                updateBusy = false
                updateWaitingPermission = true
                state.updateMessage = "需要允许「安装未知应用」后继续安装"
            }
            AppUpdater.INSTALL_BROWSER_FALLBACK -> {
                updateBusy = false
                state.updateMessage = outcome.message ?: "已打开下载页面"
            }
            else -> {
                updateBusy = false
                state.updatePhase = 5
                state.updateMessage = outcome.message ?: "安装失败"
            }
        }
    }

    private fun onInstallStatus(status: Int, message: String?) {
        AppLog.i("update  安装状态 $status ${message ?: ""}")
        if (status == AppUpdater.INSTALL_STARTED || status == 0) return
        state.updateMessage = message ?: ""
    }

    private fun maybeRetryUpdateInstall() {
        if (!updateWaitingPermission) return
        if (AppUpdater.canInstallPackages(activity)) {
            updateWaitingPermission = false
            installUpdate()
        }
    }

    fun openReleasePage() {
        openUrl(pendingInfo?.htmlUrl ?: UpdateInfo.DEFAULT_RELEASES_PAGE)
    }

    /** 检查或下载失败时的兜底：直接打开 GitHub 发布列表，让用户手动下载。 */
    fun openReleasesPage() {
        openUrl(UpdateInfo.DEFAULT_RELEASES_PAGE)
    }

    private fun openUrl(url: String) {
        try {
            activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        } catch (e: Exception) {
            AppLog.w("update  打开发布页失败", e)
        }
    }

    // ---------------------------------------------------------------- 连接方式

    fun setLinkMode(mode: LinkMode) {
        if (state.linkMode == mode) return
        if (state.streaming) {
            // 当前画面还在：切换会先断开它，所以先说清楚，由用户确认后再切。
            state.linkSwitchAsk = mode
            AppLog.i("link  正在投屏，等待用户确认是否切换到${mode.label}")
            return
        }
        applyLinkMode(mode)
    }

    /** 用户在「切换会断开当前投屏」的确认框里点了「切换」。 */
    fun confirmLinkSwitchAsk() {
        val mode = state.linkSwitchAsk ?: return
        state.linkSwitchAsk = null
        AppLog.i("link  用户确认断开当前投屏并切换到${mode.label}")
        applyLinkMode(mode)
    }

    fun cancelLinkSwitchAsk() {
        state.linkSwitchAsk = null
    }

    private fun applyLinkMode(mode: LinkMode) {
        if (state.linkMode == mode) return
        state.linkMode = mode
        prefs.setLinkMode(if (mode == LinkMode.Wifi) Prefs.LINK_WIFI else Prefs.LINK_USB)
        AppLog.i("link  连接方式 -> ${mode.label}")
        if (state.linkPrompt?.target == mode) state.linkPrompt = null
        declinedKey = null
        lastRequestKey = null
        restartSession()
    }

    fun setFill(on: Boolean) {
        state.fillScreen = on
        prefs.set(Prefs.FILL, on)
    }

    fun setOrientation(i: Int) {
        state.orientation = i
        prefs.setOrientation(
            when (i) {
                1 -> "landscape"
                2 -> "portrait"
                else -> "auto"
            },
        )
        applyOrientation()
    }

    private fun applyOrientation() {
        activity.requestedOrientation = when (state.orientation) {
            1 -> android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            2 -> android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
            else -> android.content.pm.ActivityInfo.SCREEN_ORIENTATION_FULL_USER
        }
    }

    private fun portraitNow(): Boolean =
        activity.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT

    // ---------------------------------------------------------------- 无线 / 配对

    private var lastPairActive = false
    private var lastRequestKey: String? = null
    private var lastRequestAt = 0L
    private var declinedKey: String? = null

    fun refreshLan() {
        state.pairedList = lan.paired()
        state.manualList = lan.manualTargets()
        state.lanPort = lan.boundPort()
        state.lanError = lan.lastError() ?: ""

        val active = lan.pairingActive()
        state.pairActive = active
        state.pairCode = if (active) lan.pairingCode() ?: "" else ""
        state.pairPcName = if (active) lan.pairingPcName() ?: "" else ""
        state.pairSeconds = if (active) lan.pairingRemainingSeconds() else 0
        state.pairOutcome = lan.lastPairOutcome() ?: ""
        if (state.pairOpen != active) state.pairOpen = active
        if (lastPairActive && !active) {
            val outcome = state.pairOutcome
            if (outcome.startsWith("ok:")) {
                android.widget.Toast.makeText(
                    app,
                    "已与 ${outcome.removePrefix("ok:")} 配对成功",
                    android.widget.Toast.LENGTH_SHORT,
                ).show()
            }
        }
        lastPairActive = active

        val request = lan.takeConnectRequest()
        if (request != null) onConnectRequest(request)
    }

    fun tickPairing() {
        val active = lan.pairingActive()
        if (active != state.pairActive) {
            refreshLan()
        } else if (active) {
            state.pairSeconds = lan.pairingRemainingSeconds()
        }
    }

    /** 电脑端点了「连接」：模式相同就直接连，不同就先在手机上问一句。 */
    private fun onConnectRequest(pcId: String) {
        val paired = lan.paired().firstOrNull { it.pcId == pcId }
        if (paired == null) {
            AppLog.i("lan  收到未配对电脑的连接请求：$pcId")
            return
        }
        if (state.streaming && sessionPcId == pcId) return
        if (state.linkMode != LinkMode.Wifi) {
            promptLinkSwitch(LinkMode.Wifi, paired.pcName ?: "", pcId)
            return
        }
        AppLog.i("lan  收到 ${paired.pcName} 的连接请求")
        lan.connect(paired)
        restartSession()
    }

    /**
     * 电脑请求的模式和手机当前的不一样：不默默切换，弹卡片问用户。
     * 同一波请求（电脑端每秒重发一次 connect_req）在用户点了「保持」之后不再重复弹；
     * 请求断掉几秒后再来，算新的一次请求。
     */
    private fun promptLinkSwitch(target: LinkMode, pcName: String, pcId: String) {
        if (state.linkMode == target) return
        val key = target.name + "|" + pcId
        val now = SystemClock.uptimeMillis()
        val sameBurst = key == lastRequestKey && now - lastRequestAt <= REQUEST_BURST_MS
        lastRequestKey = key
        lastRequestAt = now
        if (sameBurst && declinedKey == key) return
        if (!sameBurst) declinedKey = null
        if (state.linkPrompt != null) return
        state.linkPrompt = LinkPrompt(target, pcName.ifBlank { "电脑" }, pcId)
        AppLog.i("link  电脑请求${target.label}连接，当前${state.linkMode.label}，等待用户确认")
    }

    /** 用户在确认卡片上点了「切换到…」。 */
    fun confirmLinkSwitch() {
        val p = state.linkPrompt ?: return
        state.linkPrompt = null
        declinedKey = null
        lastRequestKey = null
        AppLog.i("link  用户确认切换到${p.target.label}")
        if (p.target == LinkMode.Wifi) {
            val paired = state.pairedList.firstOrNull { it.pcId == p.pcId }
            if (paired != null) lan.connect(paired)
        }
        applyLinkMode(p.target)
    }

    /** 用户在确认卡片上点了「保持…」：这次请求不再追问。 */
    fun dismissLinkPrompt() {
        val p = state.linkPrompt ?: return
        state.linkPrompt = null
        declinedKey = p.key
        AppLog.i("link  用户选择保持${state.linkMode.label}")
    }

    fun cancelPairing() {
        lan.cancelPairing()
        refreshLan()
    }

    fun addManualTarget(text: String): Boolean {
        val ok = lan.addManualTarget(text.trim())
        refreshLan()
        if (ok) state.manualAddress = ""
        return ok
    }

    fun removeManualTarget(host: String, port: Int) {
        lan.removeManualTarget(host, port)
        refreshLan()
    }

    fun disconnectPaired(pcId: String) {
        if (lan.isStreaming(pcId)) lan.setStreaming(pcId, false)
        lan.disconnect(pcId)
        refreshLan()
        stopSession()
        activity.finish()
    }

    fun forgetPaired(pcId: String) {
        val streaming = lan.isStreaming(pcId)
        val active = lan.activePcId() == pcId
        if (streaming) lan.setStreaming(pcId, false)
        if (active) lan.disconnect(pcId)
        val ok = lan.forget(pcId)
        AppLog.i("lan  忘记设备 $pcId -> $ok")
        refreshLan()
        if (streaming || active) {
            stopSession()
            activity.finish()
        }
    }

    // ---------------------------------------------------------------- 会话

    fun onSurfaceCreated(holder: SurfaceHolder) {
        surface = holder.surface
        decoder.setSurface(holder.surface)
        AppLog.i("surface  created ${holder.surfaceFrame.width()}x${holder.surfaceFrame.height()}")
        surfaceReady = true
        startSessionIfPossible()
    }

    fun onSurfaceChanged(holder: SurfaceHolder) {
        surface = holder.surface
        decoder.setSurface(holder.surface)
        if (!surfaceReady) {
            surfaceReady = true
            startSessionIfPossible()
        }
    }

    fun onSurfaceDestroyed() {
        surfaceReady = false
        surface = null
        decoder.setSurface(null)
    }

    fun onViewSize(w: Int, h: Int) {
        viewWidth = w
        viewHeight = h
    }

    private fun startSessionIfPossible() {
        if (started || ended || !surfaceReady || reconnectTimedOut) return
        if (Terms.needsAccept(prefs.privacy())) {
            askPrivacy()
            return
        }
        var host = "127.0.0.1"
        var port = PORT
        var token: String? = null
        var inputHost = "127.0.0.1"
        var inputPort = InputClient.PORT
        var pcId: String? = null
        var peer = "电脑"

        if (state.linkMode == LinkMode.Wifi) {
            val p = lan.activePairing()
            if (p == null || !p.isUsable()) {
                state.statusText = "等待电脑端…"
                state.castState = CastState.Waiting
                return
            }
            host = p.ip
            port = p.hostPort
            token = p.tokenHex
            inputHost = p.ip
            inputPort = p.touchPort
            pcId = p.pcId
            peer = p.pcName?.takeIf { it.isNotBlank() } ?: p.pcId
            touchSecret = canonicalSecret(TouchAuth.formatSecret(TouchAuth.parseSecret(p.tokenHex))) ?: ""
        } else {
            val fromIntent = activity.intent?.getStringExtra(EXTRA_TOUCH_SECRET)
            touchSecret = canonicalSecret(fromIntent) ?: canonicalSecret(prefs.touchSecret()) ?: ""
        }

        wireless = state.linkMode == LinkMode.Wifi
        sessionPcId = pcId
        state.peerLabel = peer
        started = true
        linkLost = false
        everConnected = false
        ensureAwake()

        input = if (wireless) InputClient(inputHost, inputPort, token) else InputClient("127.0.0.1", InputClient.PORT)
        input?.setSecret(touchSecret)
        input?.start()

        val listener = object : StreamClient.Listener {
            override fun onStatus(text: String?, streaming: Boolean) {
                main.post { onStreamStatus(text ?: "", streaming) }
            }

            override fun onVideoSize(w: Int, h: Int, fps: Int) {
                main.post { handleVideoSize(w, h, fps) }
            }

            override fun onStats(stats: Stats?) {
                if (stats == null) return
                main.post {
                    if (stats.screenHz <= 0) stats.screenHz = panelHz().toDouble()
                    state.stats = stats.copy()
                }
            }

            override fun onNote(note: String?) {
                main.post { state.note = note ?: "" }
            }

            override fun onDisconnected() {
                main.post {
                    AppLog.i("和电脑端的连接断了一会儿了，先松开屏幕，继续等它回来")
                    releaseWake()
                }
            }

            override fun onLinkLost() {
                main.post { handleLinkLost() }
            }
        }

        val c = if (wireless) {
            StreamClient(host, port, decoder, listener, currentPanelHz(), token)
        } else {
            StreamClient("127.0.0.1", PORT, decoder, listener, currentPanelHz())
        }
        if (wireless) c.setWireless(true)
        c.setPortrait(portraitNow())
        client = c
        c.start()
        AppLog.i("client started " + if (wireless) "wireless $host:$port" else "usb")
        state.statusText = "等待电脑端…"
        state.castState = CastState.Waiting
    }

    private fun onStreamStatus(text: String, streaming: Boolean) {
        if (ended) return
        val became = streaming && !wasStreaming
        wasStreaming = streaming
        state.statusText = text
        state.streaming = streaming
        if (streaming) {
            linkLost = false
            cancelReconnect()
            cancelAutoExit()
            ensureAwake()
        }
        if (wireless) sessionPcId?.let { lan.setStreaming(it, streaming) }
        refreshCastState()
        if (became) {
            AppLog.i("stream 连接成功：$text")
            maybeCheckUpdateOnConnect()
        }
    }

    private fun handleVideoSize(w: Int, h: Int, fps: Int) {
        videoWidth = w
        state.videoWidth = w
        state.videoHeight = h
        state.videoAspect = if (h > 0) w.toFloat() / h.toFloat() else 16f / 9f
        requestFrameRate(fps)
    }

    private fun handleLinkLost() {
        linkLost = true
        state.linkLost = true
        if (wireless) {
            reconnectLeft = GRACE_SECONDS
            state.reconnectSeconds = reconnectLeft
            main.removeCallbacks(reconnectTicker)
            main.postDelayed(reconnectTicker, 1000)
            refreshCastState()
        } else {
            refreshCastState()
            scheduleAutoExit()
        }
    }

    private fun refreshCastState() {
        state.castState = when {
            state.streaming -> CastState.Streaming
            linkLost && wireless && reconnectLeft > 0 -> CastState.Reconnecting
            linkLost -> CastState.Disconnected
            else -> CastState.Waiting
        }
    }

    private fun cancelReconnect() {
        main.removeCallbacks(reconnectTicker)
        reconnectLeft = 0
        state.reconnectSeconds = 0
    }

    fun reconnectNow() {
        AppLog.i("net  用户点了重新连接")
        reconnectTimedOut = false
        val c = client
        if (c == null) startSessionIfPossible() else c.reconnectNow()
    }

    /** 用户在界面上点了「断开」：结束会话并退出。 */
    fun disconnectNow() {
        val pc = sessionPcId
        if (pc != null && wireless) {
            lan.setStreaming(pc, false)
            lan.disconnect(pc)
        }
        stopSession()
        refreshLan()
        activity.finish()
    }

    private fun restartSession() {
        stopSession()
        reconnectTimedOut = false
        state.streaming = false
        state.linkLost = false
        linkLost = false
        wasStreaming = false
        everConnected = false
        cancelReconnect()
        cancelAutoExit()
        state.stats = Stats()
        state.note = ""
        state.statusText = "等待电脑端…"
        state.castState = CastState.Waiting
        startSessionIfPossible()
    }

    private fun stopSession() {
        val wasStarted = started
        started = false
        client?.shutdown()
        client = null
        input?.let {
            if (wasStarted) {
                it.notice(InputClient.APP_GONE)
                it.flush(400)
            }
            it.stop()
        }
        input = null
        decoder.reset()
        releaseWake()
        if (wireless) sessionPcId?.let { lan.setStreaming(it, false) }
        sessionPcId = null
    }

    private fun askPrivacy() {
        if (privacyAsking || activity.isFinishing) return
        privacyAsking = true
        state.privacyPrompt = true
    }

    fun acceptPrivacy() {
        prefs.setPrivacy(Terms.VERSION)
        privacyAsking = false
        state.privacyPrompt = false
        AppLog.i("已接受使用条款与隐私说明 v${Terms.VERSION}")
        startSessionIfPossible()
    }

    fun declinePrivacy() {
        privacyAsking = false
        state.privacyPrompt = false
        AppLog.i("没有同意使用条款，退出。")
        activity.finish()
    }

    private fun ensureAwake() {
        try {
            wakeLock?.acquire()
        } catch (_: Exception) {
        }
    }

    private fun releaseWake() {
        try {
            if (wakeLock?.isHeld == true) wakeLock?.release()
        } catch (_: Exception) {
        }
    }

    private fun scheduleAutoExit() {
        cancelAutoExit()
        if (!prefs.autoExit() || activity.isFinishing) return
        autoExitScheduled = true
        main.postDelayed(autoExitRunnable, AUTO_EXIT_DELAY_MS)
    }

    private fun cancelAutoExit() {
        main.removeCallbacks(autoExitRunnable)
        autoExitScheduled = false
    }

    // ---------------------------------------------------------------- 帧率

    private fun panelHz(): Float {
        val d = activity.windowManager.defaultDisplay ?: return 60f
        return d.refreshRate.takeIf { it > 0f } ?: 60f
    }

    private fun currentPanelHz(): Int {
        val hz = panelHz().roundToInt()
        return if (hz in 24..300) hz else 0
    }

    private fun requestFrameRate(fps: Int) {
        streamFps = fps
        try {
            val wm = activity.windowManager
            val d = wm.defaultDisplay ?: return
            val mode = pickMode(d, fps) ?: return
            val lp = activity.window.attributes
            if (lp.preferredDisplayModeId != mode.modeId || lp.preferredRefreshRate != mode.refreshRate) {
                lp.preferredDisplayModeId = mode.modeId
                lp.preferredRefreshRate = mode.refreshRate
                activity.window.attributes = lp
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                surface?.setFrameRate(fps.toFloat(), Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE)
            }
            AppLog.i("display  请求帧率 ${fps} Hz -> mode ${mode.modeId} (${mode.refreshRate} Hz)")
        } catch (e: Exception) {
            AppLog.w("display  请求帧率失败", e)
        }
    }

    private fun pickMode(d: Display, fps: Int): Display.Mode? {
        var best: Display.Mode? = null
        var bestDiff = Float.MAX_VALUE
        for (m in d.supportedModes) {
            val diff = abs(m.refreshRate - fps)
            if (diff < bestDiff - 0.001f || (abs(diff - bestDiff) <= 0.001f && best != null && m.refreshRate > best.refreshRate)) {
                best = m
                bestDiff = diff
            }
        }
        return best
    }

    var surfaceView: SurfaceView? = null
        private set
    private var surface: Surface? = null

    fun attachSurfaceView(v: SurfaceView) {
        surfaceView = v
    }

    // ---------------------------------------------------------------- 触摸

    private var gesture = 0
    private var lastCx = 0f
    private var lastCy = 0f
    private var startCx = 0f
    private var startCy = 0f
    private var gestureStart = 0L
    private var downX = 0f
    private var downY = 0f
    private var dragging = false
    private var longPressed = false

    private val longPressRunnable = Runnable {
        if (gesture != 1 || dragging || longPressed) return@Runnable
        longPressed = true
        val inp = input ?: return@Runnable
        inp.touch(InputClient.UP, nx(downX), ny(downY))
        inp.touch(InputClient.RCLICK, nx(downX), ny(downY))
        AppLog.i("touch  long press -> right click")
    }

    private fun nx(x: Float): Float = x / viewWidth.coerceAtLeast(1)
    private fun ny(y: Float): Float = y / viewHeight.coerceAtLeast(1)

    fun handleTouch(e: MotionEvent): Boolean {
        val inp = input ?: return true
        if (!started) return true
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                gesture = 1
                dragging = false
                longPressed = false
                downX = e.x
                downY = e.y
                inp.touch(InputClient.DOWN, nx(e.x), ny(e.y))
                main.postDelayed(longPressRunnable, LONG_PRESS_MS)
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                main.removeCallbacks(longPressRunnable)
                if (gesture == 1 && !longPressed) {
                    inp.touch(InputClient.UP, nx(if (dragging) e.x else downX), ny(if (dragging) e.y else downY))
                }
                gesture = 2
                lastCx = twoX(e)
                lastCy = twoY(e)
                startCx = lastCx
                startCy = lastCy
                gestureStart = SystemClock.uptimeMillis()
            }
            MotionEvent.ACTION_MOVE -> {
                if (e.pointerCount >= 2) {
                    if (gesture != 2) {
                        gesture = 2
                        lastCx = twoX(e)
                        lastCy = twoY(e)
                        startCx = lastCx
                        startCy = lastCy
                        gestureStart = SystemClock.uptimeMillis()
                        return true
                    }
                    val mx = twoX(e)
                    val my = twoY(e)
                    val dx = TouchMath.scrollDelta(mx - lastCx, videoWidth, viewWidth)
                    val dy = TouchMath.scrollDelta(my - lastCy, videoWidth, viewWidth)
                    lastCx = mx
                    lastCy = my
                    if (abs(dx) > 0.5f || abs(dy) > 0.5f) inp.scroll(dx, dy)
                } else if (gesture == 1) {
                    if (!dragging) {
                        if (hypot(e.x - downX, e.y - downY) <= TOUCH_SLOP) return true
                        dragging = true
                        main.removeCallbacks(longPressRunnable)
                    }
                    if (!longPressed) inp.touch(InputClient.MOVE, nx(e.x), ny(e.y))
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                if (gesture == 2) {
                    val ms = SystemClock.uptimeMillis() - gestureStart
                    val moved = abs(lastCx - startCx) + abs(lastCy - startCy)
                    if (ms < TAP_MS && moved < TAP_SLOP) {
                        inp.touch(InputClient.RCLICK, nx(e.getX(0)), ny(e.getY(0)))
                    }
                    gesture = 0
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                main.removeCallbacks(longPressRunnable)
                if (gesture == 1 && !longPressed) {
                    inp.touch(InputClient.UP, nx(if (dragging) e.x else downX), ny(if (dragging) e.y else downY))
                }
                gesture = 0
                dragging = false
                longPressed = false
            }
        }
        return true
    }

    private fun twoX(e: MotionEvent): Float = TouchMath.centroid(e.getX(0), e.getX(1))
    private fun twoY(e: MotionEvent): Float = TouchMath.centroid(e.getY(0), e.getY(1))

    companion object {
        const val PORT = 27183
        const val EXTRA_TOUCH_SECRET = "touch_secret"

        /** 电脑端 USB 启动时 `am start` 带的 extra：请手机切到有线。 */
        const val EXTRA_LINK_REQUEST = "dd_link"
        const val LINK_REQUEST_USB = "usb"
        private const val REQUEST_BURST_MS = 3000L
        private const val AUTO_EXIT_DELAY_MS = 5000L
        private const val GRACE_SECONDS = 30
        private const val TAP_MS = 300L
        private const val TAP_SLOP = 24f
        private const val LONG_PRESS_MS = 500L
        private const val TOUCH_SLOP = 24f
        private const val LAUNCH_CHECK_INTERVAL_MS = 10 * 60 * 1000L
    }
}
