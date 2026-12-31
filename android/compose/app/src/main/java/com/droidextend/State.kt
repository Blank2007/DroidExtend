package com.droidextend

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

enum class Screen { Main, Settings }

enum class LinkMode(val label: String) { Usb("有线"), Wifi("无线") }

enum class CastState { Streaming, Waiting, Disconnected, Reconnecting }

/** 电脑请求的连接方式和手机当前的不一样：等用户确认是否切换。 */
class LinkPrompt(val target: LinkMode, val pcName: String, val pcId: String) {
    val key: String get() = target.name + "|" + pcId
}

enum class SettingsTab(val label: String) {
    General("通用"),
    Hud("状态浮窗"),
    Touch("触摸"),
    Logs("后台与日志"),
    About("关于"),
}

/**
 * 整个界面的状态。所有字段都由 DxController 从真实会话 / 偏好设置写入，
 * Compose 只读它并调用 controller 的方法。
 */
class DxState {
    var appVersion by mutableStateOf("")

    var screen by mutableStateOf(Screen.Main)
    var panelOpen by mutableStateOf(false)
    var pairOpen by mutableStateOf(false)

    // 外观
    var themeMode by mutableIntStateOf(0) // 0 跟随系统, 1 浅色, 2 深色
    var dynamicColor by mutableStateOf(true)

    // 设置
    var settingsTab by mutableStateOf(SettingsTab.General)
    var licencesOpen by mutableStateOf(false)

    // 通用
    var anim by mutableStateOf(true)
    var autoExit by mutableStateOf(true)
    var gearSize by mutableIntStateOf(1)
    var gearLocked by mutableStateOf(false) // 锁定后不能拖动设置按钮
    var gearCustom by mutableStateOf(false) // 拖动过：按 gearX/gearY 摆放
    var gearX by mutableFloatStateOf(0.5f) // 按钮中心的归一化位置
    var gearY by mutableFloatStateOf(0.5f)

    // 状态浮窗
    var showHud by mutableStateOf(true)
    var hudRes by mutableStateOf(true)
    var hudBitrate by mutableStateOf(true)
    var hudLatency by mutableStateOf(true)
    var hudEncoder by mutableStateOf(true)
    var hudFontSize by mutableFloatStateOf(12f) // 8–24 sp
    var hudPosition by mutableIntStateOf(0) // 0 左上, 1 右上, 2 左下, 3 右下, 4 自定义
    var hudX by mutableFloatStateOf(0.5f) // 自定义位置的锚点，0–1（占屏幕比例）
    var hudY by mutableFloatStateOf(0.5f)
    var hudAlign by mutableIntStateOf(0) // 0 跟随位置, 1 左对齐, 2 居中, 3 右对齐
    var hudAlpha by mutableFloatStateOf(1f) // 0.3 – 1
    var hudDot by mutableStateOf(true)

    // 触摸
    var touchSecret by mutableStateOf("")

    // 后台与日志
    var logToFile by mutableStateOf(false)
    var logLines by mutableStateOf<List<String>>(emptyList())

    // 关于
    var autoCheckUpdate by mutableStateOf(true)
    var checkPrerelease by mutableStateOf(false) // 「测试版也算上」

    // 更新
    var updatePhase by mutableIntStateOf(0) // 0 空闲, 1 检查中, 2 发现新版本, 3 下载中, 4 已下载, 5 错误
    var updateProgress by mutableFloatStateOf(0f)
    var updateTitle by mutableStateOf("")
    var updateDetail by mutableStateOf("")
    var updateNotes by mutableStateOf("")
    var updateMeta by mutableStateOf("")
    var updateMessage by mutableStateOf("")
    /** 非空表示正在弹「发现新版本」提示（自动检查的结果）。 */
    var updatePrompt by mutableStateOf<UpdateInfo?>(null)
    /** 正在弹使用条款与隐私说明。 */
    var privacyPrompt by mutableStateOf(false)

    // 连接
    var linkMode by mutableStateOf(LinkMode.Usb)
    var castState by mutableStateOf(CastState.Waiting)
    var statusText by mutableStateOf("")
    var streaming by mutableStateOf(false)
    var linkLost by mutableStateOf(false)
    var reconnectSeconds by mutableIntStateOf(0)
    var peerLabel by mutableStateOf("电脑")
    var stats by mutableStateOf(Stats())
    var note by mutableStateOf("")
    var videoWidth by mutableIntStateOf(0)
    var videoHeight by mutableIntStateOf(0)
    var videoAspect by mutableFloatStateOf(16f / 9f)
    var fillScreen by mutableStateOf(true)
    var orientation by mutableIntStateOf(0) // 0 自动, 1 横屏, 2 竖屏
    var portrait by mutableStateOf(false)

    /** 非空表示正在询问用户要不要切换连接方式。 */
    var linkPrompt by mutableStateOf<LinkPrompt?>(null)

    /** 正在投屏时用户点了另一种连接方式：非空表示等用户确认（切换会断开当前画面）。 */
    var linkSwitchAsk by mutableStateOf<LinkMode?>(null)

    // 无线
    var pairedList by mutableStateOf<List<LanClient.Paired>>(emptyList())
    var manualList by mutableStateOf<List<LanClient.Manual>>(emptyList())
    var lanPort by mutableIntStateOf(0)
    var lanError by mutableStateOf("")
    var manualAddress by mutableStateOf("")

    // 配对
    var pairActive by mutableStateOf(false)
    var pairCode by mutableStateOf("")
    var pairPcName by mutableStateOf("")
    var pairSeconds by mutableIntStateOf(0)
    var pairOutcome by mutableStateOf("")
}
