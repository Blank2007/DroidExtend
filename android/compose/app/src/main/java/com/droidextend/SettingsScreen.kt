package com.droidextend

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.Layers
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.outlined.TouchApp
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import android.widget.Toast
import java.util.Locale
import kotlin.math.roundToInt

/** 设置是一个居中悬浮的小窗口，主画面留在后面；关闭后回到主画面。 */
@Composable
fun SettingsWindow(state: DxState, controller: DxController) {
    val cs = MaterialTheme.colorScheme
    BackHandler { state.screen = Screen.Main }
    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .background(Color.Black.copy(alpha = 0.48f))
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
            ) { state.screen = Screen.Main },
        contentAlignment = Alignment.Center,
    ) {
        val windowWidth = minOf(maxWidth * 0.84f, 1060.dp)
        val windowHeight = minOf(maxHeight * 0.84f, 720.dp)
        Surface(
            modifier = Modifier
                .width(windowWidth)
                .height(windowHeight)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) { },
            shape = RoundedCornerShape(32.dp),
            color = cs.surface,
            shadowElevation = 18.dp,
        ) {
            Column(Modifier.fillMaxSize()) {
                // 标题栏
                Row(
                    Modifier.fillMaxWidth().padding(start = 26.dp, end = 10.dp, top = 8.dp, bottom = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("设置", style = MaterialTheme.typography.headlineSmall)
                    Spacer(Modifier.width(10.dp))
                    Text("DroidExtend v${state.appVersion}", style = MaterialTheme.typography.labelLarge, color = cs.onSurfaceVariant)
                    Spacer(Modifier.weight(1f))
                    IconButton(onClick = { state.screen = Screen.Main }) {
                        Icon(Icons.Outlined.Close, contentDescription = "关闭设置")
                    }
                }
                HorizontalDivider(color = cs.outlineVariant.copy(alpha = 0.5f))
                Row(Modifier.weight(1f).fillMaxWidth().padding(16.dp)) {
                    // 左栏：分类导航单独一块，和右栏之间留出空隙
                    Surface(
                        modifier = Modifier.width(232.dp).fillMaxHeight(),
                        shape = RoundedCornerShape(24.dp),
                        color = cs.surfaceContainer,
                    ) {
                        Column(Modifier.fillMaxSize().padding(horizontal = 10.dp, vertical = 12.dp)) {
                            Text(
                                "设置分类",
                                style = MaterialTheme.typography.labelMedium,
                                color = cs.onSurfaceVariant,
                                modifier = Modifier.padding(start = 16.dp, bottom = 8.dp),
                            )
                            SettingsTab.entries.forEach { tab ->
                                RailItem(tab, state.settingsTab == tab) {
                                    state.settingsTab = tab
                                    if (tab != SettingsTab.About) state.licencesOpen = false
                                }
                            }
                        }
                    }
                    Spacer(Modifier.width(20.dp))
                    // 右栏：详细设置
                    Box(Modifier.weight(1f).fillMaxHeight()) {
                        AnimatedContent(
                            targetState = state.settingsTab,
                            transitionSpec = {
                                fadeIn(tween(if (state.anim) 180 else 0)) togetherWith
                                    fadeOut(tween(if (state.anim) 120 else 0))
                            },
                            label = "settingsTab",
                        ) { tab ->
                            when (tab) {
                                SettingsTab.General -> GeneralPane(state, controller)
                                SettingsTab.Hud -> HudPane(state, controller)
                                SettingsTab.Touch -> TouchPane(state, controller)
                                SettingsTab.Logs -> LogPane(state, controller)
                                SettingsTab.About -> AboutPane(state, controller)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PaneSection(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 4.dp, bottom = 8.dp),
    )
}

private fun tabIcon(tab: SettingsTab): ImageVector = when (tab) {
    SettingsTab.General -> Icons.Outlined.Tune
    SettingsTab.Hud -> Icons.Outlined.Layers
    SettingsTab.Touch -> Icons.Outlined.TouchApp
    SettingsTab.Logs -> Icons.Outlined.Description
    SettingsTab.About -> Icons.Outlined.Info
}

@Composable
private fun RailItem(tab: SettingsTab, selected: Boolean, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    val bg by animateColorAsState(
        if (selected) cs.secondaryContainer else Color.Transparent,
        tween(180),
        label = "railBg",
    )
    val fg by animateColorAsState(
        if (selected) cs.onSecondaryContainer else cs.onSurfaceVariant,
        tween(180),
        label = "railFg",
    )
    Row(
        Modifier
            .fillMaxWidth()
            .padding(bottom = 6.dp)
            .height(52.dp)
            .clip(RoundedCornerShape(26.dp))
            .background(bg)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(tabIcon(tab), null, Modifier.size(22.dp), tint = fg)
        Spacer(Modifier.width(12.dp))
        Text(tab.label, style = MaterialTheme.typography.titleMedium, color = fg)
    }
}

// ------------------------------------------------------------------ 通用

@Composable
private fun GeneralPane(state: DxState, controller: DxController) {
    val cs = MaterialTheme.colorScheme
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
        PaneTitle("通用", "动画、自动退出与设置按钮。")
        PaneSection("行为")
        DxCard {
            DxSwitchRow("界面动画", "页面与浮层的过渡动画", state.anim) { controller.setAnim(it) }
            HorizontalDivider(Modifier.padding(vertical = 4.dp))
            DxSwitchRow("断开连接后 5 秒自动退出", "电脑停止投屏后自动关闭画面", state.autoExit) { controller.setAutoExit(it) }
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("设置按钮")
        DxCard {
            Text("设置按钮大小", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(10.dp))
            SegmentRow(listOf("小", "中", "大", "特大"), state.gearSize) { controller.setGearSize(it) }
            Spacer(Modifier.height(12.dp))
            DxSwitchRow("锁定设置按钮位置", "打开后不能拖动按钮，只能点击", state.gearLocked) { controller.setGearLocked(it) }
            Spacer(Modifier.height(8.dp))
            HorizontalDivider(Modifier.padding(vertical = 2.dp))
            Spacer(Modifier.height(12.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("把按钮放回右上角", style = MaterialTheme.typography.titleMedium)
                    Text("拖动过设置按钮后可用", style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
                }
                DxButton("重置") { controller.resetGear() }
            }
        }
    }
}

// ------------------------------------------------------------------ 状态浮窗

@Composable
private fun HudPane(state: DxState, controller: DxController) {
    val cs = MaterialTheme.colorScheme
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
        PaneTitle("状态浮窗", "选择投屏时浮窗要显示的读数；位置、对齐与字号都可以自己调。")
        PaneSection("显示")
        DxCard {
            DxSwitchRow("显示状态浮窗", "投屏时在所选位置显示实时读数", state.showHud) { controller.setShowHud(it) }
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("显示内容")
        DxCard {
            val on = state.showHud
            DxSwitchRow("分辨率与帧率", null, state.hudRes, enabled = on) { controller.setHudItem(Prefs.HUD_RESOLUTION, it) }
            DxSwitchRow("码率", null, state.hudBitrate, enabled = on) { controller.setHudItem(Prefs.HUD_BITRATE, it) }
            DxSwitchRow("延迟", null, state.hudLatency, enabled = on) { controller.setHudItem(Prefs.HUD_LATENCY, it) }
            DxSwitchRow("编码信息", null, state.hudEncoder, enabled = on) { controller.setHudItem(Prefs.HUD_ENCODER, it) }
            Spacer(Modifier.height(4.dp))
            Text("取消勾选的项目不会在状态浮窗里显示；投屏时立即生效。", style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("位置与对齐")
        DxCard {
            Text("位置", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(8.dp))
            SegmentRow(listOf("左上", "右上", "左下", "右下", "自定义"), state.hudPosition) { controller.setHudPosition(it) }
            if (state.hudPosition == 4) {
                Spacer(Modifier.height(10.dp))
                Text("横向  X  ${(state.hudX * 100).roundToInt()}%", style = MaterialTheme.typography.bodyMedium)
                Slider(value = state.hudX, onValueChange = { controller.setHudAnchor(it, state.hudY) }, valueRange = 0f..1f)
                Text("纵向  Y  ${(state.hudY * 100).roundToInt()}%", style = MaterialTheme.typography.bodyMedium)
                Slider(value = state.hudY, onValueChange = { controller.setHudAnchor(state.hudX, it) }, valueRange = 0f..1f)
                Text("也可以直接在下面的预览里拖动浮窗。", style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
            Spacer(Modifier.height(10.dp))
            HorizontalDivider(Modifier.padding(vertical = 4.dp))
            Spacer(Modifier.height(6.dp))
            Text("对齐方式", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(8.dp))
            SegmentRow(listOf("跟随位置", "左对齐", "居中", "右对齐"), state.hudAlign) { controller.setHudAlign(it) }
            Spacer(Modifier.height(6.dp))
            Text(
                "跟随位置：左上、左下左对齐，右上、右下右对齐；自定义位置按左对齐摆放。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("外观")
        DxCard {
            Text("字体大小  ${spText(state.hudFontSize)} sp", style = MaterialTheme.typography.titleMedium)
            Slider(
                value = state.hudFontSize,
                onValueChange = { controller.setHudFont((it * 2f).roundToInt() / 2f) },
                valueRange = 8f..24f,
                enabled = state.showHud,
            )
            Spacer(Modifier.height(2.dp))
            DxSwitchRow("状态圆点", "投屏中显示绿色小圆点", state.hudDot, enabled = state.showHud) { controller.setHudDot(it) }
            Spacer(Modifier.height(2.dp))
            Text(
                "不透明度  ${(state.hudAlpha * 100).roundToInt()}%",
                style = MaterialTheme.typography.titleMedium,
            )
            Slider(
                value = state.hudAlpha,
                onValueChange = { controller.setHudAlpha(it) },
                valueRange = 0.3f..1f,
                enabled = state.showHud,
            )
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("实时预览")
        DxCard(container = cs.surfaceContainerHighest) {
            HudPreview(state, controller)
            Spacer(Modifier.height(8.dp))
            Text(
                if (!state.streaming) "未在投屏，显示的是示例数据；预览按屏幕比例缩小。"
                else "正在投屏：预览使用当前的真实读数，按屏幕比例缩小。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
            Spacer(Modifier.height(2.dp))
            Text(
                "预览与投屏时的状态浮窗使用同一套格式；投屏中会跟随真实读数实时刷新。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
        }
    }
}

private fun spText(v: Float): String =
    if (v == v.roundToInt().toFloat()) v.roundToInt().toString() else String.format(Locale.US, "%.1f", v)

private fun castLabel(s: CastState): String = when (s) {
    CastState.Streaming -> "投屏中"
    CastState.Waiting -> "等待电脑端"
    CastState.Disconnected -> "已断开连接"
    CastState.Reconnecting -> "正在重连"
}

/** 按屏幕比例缩小的预览：浮窗按所选位置 / 对齐 / 字号 / 不透明度摆放，可以直接拖动。 */
@Composable
private fun HudPreview(state: DxState, controller: DxController) {
    val cfg = LocalConfiguration.current
    val screenW = cfg.screenWidthDp.dp
    val screenH = cfg.screenHeightDp.dp
    val density = LocalDensity.current
    val padH = with(density) { 12.dp.roundToPx() }
    val padV = with(density) { 14.dp.roundToPx() }
    var hudSize by remember { mutableStateOf(IntSize.Zero) }
    val empty = !state.hudRes && !state.hudBitrate && !state.hudLatency && !state.hudEncoder
    val sampleStats = if (state.streaming) state.stats else Stats().apply {
        width = 2560
        height = 1600
        fps = 60
        streamFps = 60.0
        shownFps = 60.0
        screenHz = 60.0
        mbps = 6.25
        latencyMs = 6.0
    }
    val sampleNote = if (state.streaming) state.note else "NVENC VBR Q18"
    BoxWithConstraints(
        Modifier
            .fillMaxWidth()
            .aspectRatio(screenW / screenH)
            .clip(RoundedCornerShape(18.dp))
            .background(Brush.linearGradient(listOf(Color(0xFF0B1F33), Color(0xFF102A43), Color(0xFF07121E)))),
    ) {
        val wPx = constraints.maxWidth
        val hPx = constraints.maxHeight
        val fontScale = maxWidth / screenW
        val topInset = with(density) { hudTopInsetDp(state, fontScale).roundToPx() }
        // 假桌面：一小块内容，方便看浮窗在亮/暗画面上的对比度
        Column(Modifier.align(Alignment.Center).fillMaxWidth(0.42f)) {
            Text(
                "电脑桌面",
                color = Color(0xFFEAF0F8),
                fontSize = (20f * fontScale).coerceAtLeast(11f).sp,
                fontWeight = FontWeight.Medium,
            )
            Spacer(Modifier.height(6.dp))
            repeat(3) { i ->
                Box(
                    Modifier
                        .padding(bottom = 5.dp)
                        .fillMaxWidth(0.95f - i * 0.22f)
                        .height(6.dp)
                        .clip(RoundedCornerShape(3.dp))
                        .background(Color(0xFF263444)),
                )
            }
        }
        // 真实画面里有个设置按钮（默认右上角，可以拖动）；预览里也画一个，浮窗会让开它。
        val gearSizePx = with(density) { (gearSizeDp(state.gearSize) * fontScale).roundToPx() }
        val gearPadPx = with(density) { (16.dp * fontScale).roundToPx() }
        val (gx, gy) = gearTopLeftPx(state, wPx, hPx, gearSizePx, gearPadPx)
        Box(
            Modifier
                .offset { IntOffset(gx, gy) }
                .size(gearSizeDp(state.gearSize) * fontScale)
                .clip(CircleShape)
                .background(Color(0x99000000)),
        )
        if (state.showHud && !empty) {
            Layout(
                content = {
                    HudReadout(
                        state = state,
                        stats = sampleStats,
                        note = sampleNote,
                        modifier = Modifier
                            .onSizeChanged { hudSize = it }
                            // 直接在预览里拖浮窗本身：位置变成「自定义」，在预览外拖动仍然滚动设置页。
                            .pointerInput(wPx, hPx) {
                                var tx = 0f
                                var ty = 0f
                                detectDragGestures(
                                    onDragStart = {
                                        val sz = hudSize
                                        val (sx, sy) = hudTopLeftPx(state, wPx, hPx, sz.width, sz.height, padH, padV, topInset)
                                        tx = sx.toFloat()
                                        ty = sy.toFloat()
                                    },
                                    onDrag = { change, amount ->
                                        change.consume()
                                        val sz = hudSize
                                        val maxX = (wPx - sz.width).coerceAtLeast(0).toFloat()
                                        val maxY = (hPx - sz.height).coerceAtLeast(0).toFloat()
                                        tx = (tx + amount.x).coerceIn(0f, maxX)
                                        ty = (ty + amount.y).coerceIn(0f, maxY)
                                        val anchorX = when (hudEffectiveAlign(state)) {
                                            1 -> tx + sz.width / 2f
                                            2 -> tx + sz.width
                                            else -> tx
                                        }
                                        controller.setHudPosition(4)
                                        controller.setHudAnchor(
                                            if (wPx > 0) (anchorX / wPx).coerceIn(0f, 1f) else 0f,
                                            if (hPx > 0) (ty / hPx).coerceIn(0f, 1f) else 0f,
                                        )
                                    },
                                )
                            },
                        fontScale = fontScale,
                    )
                },
                modifier = Modifier.fillMaxSize(),
            ) { measurables, constraints ->
                val placeable = measurables.first().measure(constraints.copy(minWidth = 0, minHeight = 0))
                val (x, y) = hudTopLeftPx(state, constraints.maxWidth, constraints.maxHeight, placeable.width, placeable.height, padH, padV, topInset)
                layout(constraints.maxWidth, constraints.maxHeight) { placeable.place(x, y) }
            }
        } else {
            Text(
                if (!state.showHud) "状态浮窗已关闭" else "（没有勾选任何项目）",
                color = Color.White.copy(alpha = 0.6f),
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.align(Alignment.Center),
            )
        }
    }
}

// ------------------------------------------------------------------ 触摸

@Composable
private fun TouchPane(state: DxState, controller: DxController) {
    val cs = MaterialTheme.colorScheme
    val context = LocalContext.current
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
        PaneTitle("触摸", "手势说明与可选的触摸认证。")
        PaneSection("手势")
        DxCard {
            GestureRow("单指点击", "单击左键")
            GestureRow("单指连点两下", "双击左键")
            GestureRow("单指拖动", "按住左键拖动（选中、移动窗口、拉选框）")
            GestureRow("单指长按半秒", "单击右键")
            GestureRow("双指上下滑动", "滚轮")
            GestureRow("双指快速轻点", "单击右键")
            Spacer(Modifier.height(8.dp))
            Text(
                "手指落下时那一点点抖动不会被当成拖动，点一下就是点一下。拖动的位置按画面帧率发送（约每秒 60 次），并且只发最新的那一个；但按下、抬起、右键、滚轮一个都不会少。连点两下要落在同一处附近才算双击，程序会把第二下对齐到第一下的位置。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("触摸认证（可选）")
        DxCard {
            Text(
                "填入与电脑端相同的 64 位十六进制密钥后，触摸输入会要求先通过认证。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
            Spacer(Modifier.height(8.dp))
            Text(
                if (state.touchSecret.isBlank()) "当前：未设置（旧版未认证行为）"
                else "当前：已设置 · 指纹 ${state.touchSecret.take(12)}…",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
            Spacer(Modifier.height(8.dp))
            OutlinedTextField(
                value = state.touchSecret,
                onValueChange = { state.touchSecret = it },
                placeholder = { Text("64 位十六进制密钥") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(16.dp),
            )
            Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                DxButton("保存密钥", primary = true) {
                    if (controller.saveTouchSecret(state.touchSecret)) {
                        Toast.makeText(context, "密钥已保存", Toast.LENGTH_SHORT).show()
                    } else {
                        Toast.makeText(context, "密钥格式不对：需要 64 位十六进制", Toast.LENGTH_SHORT).show()
                    }
                }
                DxButton("清除密钥") { controller.clearTouchSecret() }
            }
        }
    }
}

@Composable
private fun GestureRow(label: String, action: String) {
    Row(Modifier.fillMaxWidth().padding(vertical = 5.dp)) {
        Text(
            label,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Medium,
            modifier = Modifier.width(150.dp),
        )
        Text(action, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

// ------------------------------------------------------------------ 后台与日志

@Composable
private fun LogPane(state: DxState, controller: DxController) {
    val cs = MaterialTheme.colorScheme
    val context = LocalContext.current
    LaunchedEffect(Unit) { controller.refreshLog() }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
        PaneTitle("后台与日志", "保持后台连接与诊断日志。")
        PaneSection("后台运行")
        DxCard {
            Text("保持连接", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(4.dp))
            Text(KeepAlive.stateText(context), style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                DxButton("自启动白名单") { controller.openAutostart() }
                DxButton("省电设置") { controller.openBatterySettings() }
            }
            Spacer(Modifier.height(8.dp))
            Text(
                "在「最近任务」里把本应用下拉锁定，按「清理全部」时才不会被一起清掉。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("诊断日志")
        DxCard {
            DxSwitchRow("把日志写到文件", "排查问题时方便导出", state.logToFile) { controller.setLogging(it) }
            if (state.logToFile) {
                Spacer(Modifier.height(6.dp))
                Text(
                    "日志文件：\n${AppLog.path()}\n\n只保留最近 512 KB，写满后自动丢弃最旧的内容。",
                    style = MaterialTheme.typography.bodySmall,
                    color = cs.onSurfaceVariant,
                )
                Spacer(Modifier.height(8.dp))
                DxButton("清空日志") { controller.clearLog() }
            }
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("日志")
        LogViewer(state, controller)
    }
}

/** 像电脑端一样的日志查看：标题 + 复制 / 清空 / 展开，下面是可滚动的等宽日志行。 */
@Composable
private fun LogViewer(state: DxState, controller: DxController) {
    val cs = MaterialTheme.colorScheme
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    var expanded by remember { mutableStateOf(false) }
    // 停在这一页时每秒读一次新写入的日志；离开这一页协程就结束。
    LaunchedEffect(Unit) {
        while (true) {
            controller.refreshLog()
            delay(1000)
        }
    }
    DxCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("日志", style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
            DxButton("复制") {
                clipboard.setText(AnnotatedString(state.logLines.joinToString("\n")))
                Toast.makeText(context, "已复制日志", Toast.LENGTH_SHORT).show()
            }
            Spacer(Modifier.width(8.dp))
            DxButton("清空") { controller.clearLog() }
            Spacer(Modifier.width(8.dp))
            DxButton(if (expanded) "收起" else "展开") { expanded = !expanded }
        }
        Spacer(Modifier.height(10.dp))
        Box(
            Modifier
                .fillMaxWidth()
                .height(if (expanded) 420.dp else 220.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(Color(0xFF0D1117))
                .verticalScroll(rememberScrollState())
                .padding(12.dp),
        ) {
            if (state.logLines.isEmpty()) {
                Text(
                    if (!state.logToFile) "文件日志未开启。打开上面的「把日志写到文件」后，新的日志会写到这里。"
                    else "暂无日志。日志已清空，或还没有新的事件写入。",
                    color = Color(0xFF8B98A9),
                    style = MaterialTheme.typography.bodySmall,
                )
            } else {
                Column {
                    state.logLines.forEach { line ->
                        Text(
                            line,
                            color = Color(0xFFC9D4E3),
                            fontSize = 11.sp,
                            lineHeight = 17.sp,
                            fontFamily = FontFamily.Monospace,
                        )
                    }
                }
            }
        }
        Spacer(Modifier.height(6.dp))
        Text(
            if (!state.logToFile && state.logLines.isNotEmpty()) {
                "文件日志已关闭 · 显示的是之前写入的内容 · 共 ${state.logLines.size} 行"
            } else {
                "共 ${state.logLines.size} 行 · 只显示最近 400 行 · 日志文件上限 512 KB"
            },
            style = MaterialTheme.typography.bodySmall,
            color = cs.onSurfaceVariant,
        )
    }
}

// ------------------------------------------------------------------ 关于

@Composable
private fun AboutPane(state: DxState, controller: DxController) {
    if (state.licencesOpen) {
        LicencesPane(state)
        return
    }
    val cs = MaterialTheme.colorScheme
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
        PaneTitle("关于", "版本信息、应用内更新与开源致谢。")
        PaneSection("版本与更新")
        UpdateCard(state, controller)
        Spacer(Modifier.height(16.dp))
        PaneSection("更多")
        DxCard {
            DxSwitchRow("自动检查更新", null, state.autoCheckUpdate) { controller.setAutoCheckUpdate(it) }
            Text(
                "打开应用或连接电脑时在后台检查新版本；发现新版本会先询问是否更新，不会自动下载或安装。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
            Spacer(Modifier.height(6.dp))
            HorizontalDivider(Modifier.padding(vertical = 6.dp))
            DxSwitchRow("测试版也算上", null, state.checkPrerelease) { controller.setCheckPrerelease(it) }
            Text(
                "打开后，检查更新时也会看 GitHub 上的测试版（beta）；关闭时只提供正式版。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
            Spacer(Modifier.height(6.dp))
            HorizontalDivider(Modifier.padding(vertical = 6.dp))
            Row(
                Modifier.fillMaxWidth().clickable { state.licencesOpen = true }.padding(vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("开源许可与致谢", style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                Text("查看 ›", style = MaterialTheme.typography.labelLarge, color = cs.primary)
            }
        }
        Spacer(Modifier.height(16.dp))
        PaneSection("作者与项目")
        DxCard {
            val uri = LocalUriHandler.current
            LinkRow("作者", "Void_Blank（@Blank2007）") { uri.openUri("https://github.com/Blank2007") }
            HorizontalDivider(Modifier.padding(vertical = 4.dp))
            LinkRow("项目地址", "github.com/Blank2007/DroidExtend") { uri.openUri("https://github.com/Blank2007/DroidExtend") }
            HorizontalDivider(Modifier.padding(vertical = 4.dp))
            LinkRow("问题反馈", "github.com/Blank2007/DroidExtend/issues") {
                uri.openUri("https://github.com/Blank2007/DroidExtend/issues")
            }
        }
        Spacer(Modifier.height(16.dp))
        Text(
            "DroidExtend · v${state.appVersion}\n设置与配对记录保存在本机，重新打开应用后仍然生效。",
            style = MaterialTheme.typography.bodySmall,
            color = cs.onSurfaceVariant,
        )
    }
}

@Composable
private fun LinkRow(title: String, value: String, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            Text(value, style = MaterialTheme.typography.bodySmall, color = cs.primary)
        }
        Text("↗", style = MaterialTheme.typography.labelLarge, color = cs.primary)
    }
}

@Composable
private fun UpdateCard(state: DxState, controller: DxController) {
    val cs = MaterialTheme.colorScheme
    DxCard {
        Text("当前版本", style = MaterialTheme.typography.labelMedium, color = cs.onSurfaceVariant)
        Spacer(Modifier.height(2.dp))
        Text("v${state.appVersion}", style = MaterialTheme.typography.headlineMedium)
        Spacer(Modifier.height(10.dp))
        when (state.updatePhase) {
            1 -> Row(verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                Spacer(Modifier.width(10.dp))
                Text("正在检查更新…", style = MaterialTheme.typography.bodyMedium)
            }
            else -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                DxButton(
                    text = if (state.updatePhase == 0 || state.updatePhase == 5) "检查更新" else "重新检查",
                    onClick = { controller.checkUpdate(true) },
                    primary = state.updatePhase == 0 || state.updatePhase == 5,
                    icon = Icons.Outlined.Refresh,
                )
            }
        }
        if (state.updatePhase == 0 || state.updatePhase == 5) {
            if (state.updateMessage.isNotEmpty()) {
                Spacer(Modifier.height(8.dp))
                Text(
                    state.updateMessage,
                    style = MaterialTheme.typography.bodySmall,
                    color = if (state.updatePhase == 5) cs.error else cs.onSurfaceVariant,
                )
            }
            if (state.updatePhase == 5) {
                Spacer(Modifier.height(10.dp))
                DxButton("去浏览器下载", icon = Icons.Outlined.Download) { controller.openReleasesPage() }
                Spacer(Modifier.height(6.dp))
                Text(
                    "也可以在浏览器打开 GitHub 发布页查看：",
                    style = MaterialTheme.typography.bodySmall,
                    color = cs.onSurfaceVariant,
                )
                Text(
                    UpdateInfo.DEFAULT_RELEASES_PAGE,
                    style = MaterialTheme.typography.bodySmall,
                    color = cs.primary,
                )
            }
        }
        if (state.updatePhase in 2..4) {
            Spacer(Modifier.height(14.dp))
            Text("发现新版本 ${state.updateTitle}", style = MaterialTheme.typography.titleLarge, color = cs.primary)
            if (state.updateDetail.isNotEmpty()) {
                Spacer(Modifier.height(4.dp))
                Text(state.updateDetail, style = MaterialTheme.typography.bodyMedium)
            }
            if (state.updateMeta.isNotEmpty()) {
                Spacer(Modifier.height(4.dp))
                Text(state.updateMeta, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
            Spacer(Modifier.height(10.dp))
            when (state.updatePhase) {
                2 -> DxButton("下载并安装", primary = true, icon = Icons.Outlined.Download) { controller.downloadUpdate() }
                3 -> {
                    LinearProgressIndicator(
                        progress = { state.updateProgress },
                        modifier = Modifier.fillMaxWidth().height(8.dp).clip(RoundedCornerShape(4.dp)),
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        "正在下载 ${state.updateTitle}… ${(state.updateProgress * 100).toInt()}%",
                        style = MaterialTheme.typography.bodySmall,
                        color = cs.onSurfaceVariant,
                    )
                }
                else -> {
                    LinearProgressIndicator(
                        progress = { 1f },
                        modifier = Modifier.fillMaxWidth().height(8.dp).clip(RoundedCornerShape(4.dp)),
                    )
                    Spacer(Modifier.height(6.dp))
                    if (state.updateMessage.isNotEmpty()) {
                        Text(
                            state.updateMessage,
                            style = MaterialTheme.typography.bodySmall,
                            color = cs.onSurfaceVariant,
                        )
                    }
                    Spacer(Modifier.height(8.dp))
                    DxButton("安装更新", primary = true) { controller.installUpdate() }
                }
            }
            Spacer(Modifier.height(14.dp))
            HorizontalDivider()
            Spacer(Modifier.height(10.dp))
            Text("更新说明", style = MaterialTheme.typography.titleMedium, color = cs.primary)
            Spacer(Modifier.height(4.dp))
            if (state.updateNotes.isNotBlank()) {
                Text(state.updateNotes, style = MaterialTheme.typography.bodyMedium)
            }
            Spacer(Modifier.height(8.dp))
            DxButton("打开发布页") { controller.openReleasePage() }
        }
    }
}

@Composable
private fun LicencesPane(state: DxState) {
    val cs = MaterialTheme.colorScheme
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
        TextButton(onClick = { state.licencesOpen = false }, contentPadding = PaddingValues(horizontal = 4.dp)) {
            Text("‹ 返回关于")
        }
        Spacer(Modifier.height(4.dp))
        Text("开源许可与致谢", style = MaterialTheme.typography.headlineMedium)
        Spacer(Modifier.height(16.dp))
        DxCard {
            Text("界面与实现", style = MaterialTheme.typography.titleSmall, color = cs.primary)
            Spacer(Modifier.height(6.dp))
            Text(
                "DroidExtend 安卓端的界面与功能由项目自行实现，使用 Android 平台自带的组件，未打包第三方界面或网络库。",
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        Spacer(Modifier.height(12.dp))
        DxCard {
            Text("致谢", style = MaterialTheme.typography.titleSmall, color = cs.primary)
            Spacer(Modifier.height(6.dp))
            Text("感谢所有使用、反馈并帮助改进 DroidExtend 的人。", style = MaterialTheme.typography.bodyMedium)
        }
        Spacer(Modifier.height(12.dp))
        DxCard {
            Text("开源组件", style = MaterialTheme.typography.titleSmall, color = cs.primary)
            Spacer(Modifier.height(6.dp))
            Text(
                "本界面使用 Jetpack Compose 与 Material 3（Apache License 2.0）构建。",
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}
