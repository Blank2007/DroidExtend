package com.droidextend

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import java.util.Locale
import kotlin.math.roundToInt

@Composable
fun MainScreen(state: DxState, controller: DxController) {
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        VideoLayer(state, controller)
        HudLayer(state)
        GearLayer(state, controller)
        AnimatedContent(
            targetState = state.castState,
            transitionSpec = {
                fadeIn(tween(if (state.anim) 220 else 0)) togetherWith fadeOut(tween(if (state.anim) 140 else 0))
            },
            label = "castState",
            modifier = Modifier.align(Alignment.Center),
        ) { castState ->
            when (castState) {
                CastState.Waiting -> CenterMessage(
                    title = "等待电脑端…",
                    lines = if (state.linkMode == LinkMode.Wifi) {
                        listOf("在电脑端点「连接」或「开始投屏」，手机就会自动连上", "点右上角的按钮可以打开投屏设置")
                    } else {
                        listOf("把数据线插到电脑上，在电脑端点「开始投屏」", "点右上角的按钮可以打开投屏设置")
                    },
                )
                CastState.Disconnected -> CenterMessage(
                    title = "已断开连接",
                    lines = listOf(if (state.linkMode == LinkMode.Wifi) "电脑已停止投屏" else "电脑已停止投屏，插回数据线会自动恢复"),
                )
                CastState.Reconnecting -> ReconnectCard(state, controller)
                CastState.Streaming -> Box { }
            }
        }
    }
}

/** 视频画面：按视频宽高比适配屏幕（铺满=裁切填满，否则留黑边）。 */
@Composable
private fun VideoLayer(state: DxState, controller: DxController) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val aspect = state.videoAspect.takeIf { it > 0.05f } ?: (16f / 9f)
        val fill = state.fillScreen && !state.portrait
        val ratio = maxWidth / maxHeight
        val vw: androidx.compose.ui.unit.Dp
        val vh: androidx.compose.ui.unit.Dp
        if (fill) {
            if (ratio > aspect) {
                vw = maxWidth
                vh = maxWidth / aspect
            } else {
                vw = maxHeight * aspect
                vh = maxHeight
            }
        } else {
            if (ratio > aspect) {
                vw = maxHeight * aspect
                vh = maxHeight
            } else {
                vw = maxWidth
                vh = maxWidth / aspect
            }
        }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            AndroidView(
                factory = { ctx -> VideoSurfaceView(ctx, controller) },
                modifier = Modifier.size(vw, vh),
            )
        }
    }
}

/** 状态浮窗：在系统栏以内的安全区里按位置（四角或自定义 XY）摆放。 */
@Composable
private fun HudLayer(state: DxState) {
    val density = LocalDensity.current
    val padH = with(density) { 12.dp.roundToPx() }
    val padV = with(density) { 14.dp.roundToPx() }
    val topInset = with(density) { hudTopInsetDp(state).roundToPx() }
    Box(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Layout(
            content = {
                AnimatedVisibility(
                    visible = state.showHud && state.streaming,
                    enter = fadeIn(tween(if (state.anim) 260 else 0)),
                    exit = fadeOut(tween(if (state.anim) 180 else 0)),
                ) { HudReadout(state) }
            },
            modifier = Modifier.fillMaxSize(),
        ) { measurables, constraints ->
            // AnimatedVisibility 隐藏时不会测量任何子项，这时 measurables 是空的。
            val placeable = measurables.firstOrNull()?.measure(constraints.copy(minWidth = 0, minHeight = 0))
            val w = constraints.maxWidth
            val h = constraints.maxHeight
            layout(w, h) {
                if (placeable != null) {
                    val (x, y) = hudTopLeftPx(state, w, h, placeable.width, placeable.height, padH, padV, topInset)
                    placeable.place(x, y)
                }
            }
        }
    }
}

/** 0 左对齐, 1 居中, 2 右对齐。「跟随位置」时右边两个位置右对齐；自定义位置固定按左对齐摆放。 */
internal fun hudEffectiveAlign(state: DxState): Int = when (state.hudAlign) {
    1 -> 0
    2 -> 1
    3 -> 2
    else -> when (state.hudPosition) {
        1, 3 -> 2
        else -> 0
    }
}

/** 设置按钮的直径（四档大小）。 */
internal fun gearSizeDp(level: Int) = when (level) {
    0 -> 40.dp
    1 -> 48.dp
    2 -> 56.dp
    else -> 64.dp
}

/**
 * 设置按钮没被拖走时默认在右上角：浮窗选右上就让到按钮下面，别被它压住。
 * scale 是预览的缩放比例（真实屏幕是 1）。
 */
internal fun hudTopInsetDp(state: DxState, scale: Float = 1f): androidx.compose.ui.unit.Dp {
    val conflict = !state.gearCustom && state.hudPosition == 1
    return if (conflict) (10.dp + gearSizeDp(state.gearSize)) * scale else 0.dp
}

/** 设置按钮左上角在安全区里的像素坐标：默认右上角；拖动后按归一化中心点摆放。 */
internal fun gearTopLeftPx(state: DxState, w: Int, h: Int, sizePx: Int, padPx: Int): Pair<Int, Int> {
    if (!state.gearCustom) return Pair((w - padPx - sizePx).coerceAtLeast(0), padPx)
    val x = (state.gearX * w - sizePx / 2f).roundToInt().coerceIn(0, (w - sizePx).coerceAtLeast(0))
    val y = (state.gearY * h - sizePx / 2f).roundToInt().coerceIn(0, (h - sizePx).coerceAtLeast(0))
    return Pair(x, y)
}

/** 浮窗左上角在安全区里的像素坐标（安全区尺寸 w × h，浮窗尺寸 pw × ph）。 */
internal fun hudTopLeftPx(
    state: DxState,
    w: Int,
    h: Int,
    pw: Int,
    ph: Int,
    padH: Int,
    padV: Int,
    topInset: Int = 0,
): Pair<Int, Int> {
    var x: Int
    var y: Int
    if (state.hudPosition == 4) {
        val anchorX = (state.hudX * w).roundToInt()
        x = when (hudEffectiveAlign(state)) {
            1 -> anchorX - pw / 2
            2 -> anchorX - pw
            else -> anchorX
        }
        y = (state.hudY * h).roundToInt()
    } else {
        val right = state.hudPosition == 1 || state.hudPosition == 3
        val bottom = state.hudPosition == 2 || state.hudPosition == 3
        x = if (right) w - pw - padH else padH
        y = if (bottom) h - ph - padV else padV + topInset
    }
    return x.coerceIn(0, maxOf(0, w - pw)) to y.coerceIn(0, maxOf(0, h - ph))
}

/**
 * 状态浮窗的读数：和旧版一样没有背景，只是带硬阴影的小号浅色文字。
 * 字号、位置、对齐、不透明度与状态圆点可以在「设置 › 状态浮窗」里调。
 * [fontScale] 只给设置里的按比例缩小的预览用。
 */
@Composable
fun HudReadout(
    state: DxState,
    modifier: Modifier = Modifier,
    fontScale: Float = 1f,
    align: Int = hudEffectiveAlign(state),
    stats: Stats = state.stats,
    note: String = state.note,
) {
    val scale = state.hudFontSize / 12f * fontScale
    val a = state.hudAlpha
    val mainColor = Color.White.copy(alpha = a)
    val dimColor = Color.White.copy(alpha = 0.72f * a)
    val shadowColor = Color.Black.copy(alpha = 0.8f * a)
    val mainFont = state.hudFontSize * fontScale
    val subFont = mainFont * 0.875f
    // 三行共用一个行高：副行不再按自己的小字号打 1.6 倍，行距更均匀也更松。
    val lineHeight = mainFont * HUD_LINE_HEIGHT
    val mainStyle = TextStyle(
        fontSize = mainFont.sp,
        lineHeight = lineHeight.sp,
        fontWeight = FontWeight.Medium,
        shadow = Shadow(shadowColor, Offset(1.5f, 1.5f), 2f),
    )
    val subStyle = mainStyle.copy(
        fontWeight = FontWeight.Normal,
        fontSize = subFont.sp,
    )
    val textAlign = when (align) {
        1 -> TextAlign.Center
        2 -> TextAlign.End
        else -> TextAlign.Start
    }
    val lines = ArrayList<HudText>(3)
    if (state.hudRes) lines.add(HudText(hudLine1(stats), true))
    val rates = hudRateLine(stats, state)
    if (rates.isNotEmpty()) lines.add(HudText(rates, !state.hudRes))
    if (state.hudEncoder && note.isNotEmpty()) lines.add(HudText(note, false))
    val dotColorValue = dotColor(stats)
    val dotSize = 6.8.dp * scale
    val dotGap = 6.dp * scale

    if (align == 1) {
        Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
            if (state.hudDot) {
                Box(
                    Modifier
                        .padding(bottom = 6.dp * scale)
                        .size(dotSize)
                        .clip(CircleShape)
                        .background(dotColorValue.copy(alpha = a)),
                )
            }
            lines.forEach { line ->
                Text(
                    line.text,
                    color = if (line.primary) mainColor else dimColor,
                    style = if (line.primary) mainStyle else subStyle,
                    textAlign = textAlign,
                )
            }
        }
    } else {
        val dotLeft = align == 0
        val indent = if (state.hudDot) dotSize + dotGap else 0.dp
        Column(modifier, horizontalAlignment = if (dotLeft) Alignment.Start else Alignment.End) {
            lines.forEachIndexed { index, line ->
                if (index == 0) {
                    // 圆点和第一行在同一个 Row 里按文字的实际行高居中，字号调大调小都不会跑偏。
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (state.hudDot && dotLeft) {
                            HudDot(scale, a, dotColorValue, Modifier.padding(end = dotGap))
                        }
                        Text(
                            line.text,
                            color = if (line.primary) mainColor else dimColor,
                            style = if (line.primary) mainStyle else subStyle,
                            textAlign = textAlign,
                        )
                        if (state.hudDot && !dotLeft) {
                            HudDot(scale, a, dotColorValue, Modifier.padding(start = dotGap))
                        }
                    }
                } else {
                    // 副行与第一行文字本身对齐（而不是与包含圆点的整行对齐），左/右对齐都不被圆点带偏。
                    Text(
                        line.text,
                        color = if (line.primary) mainColor else dimColor,
                        style = if (line.primary) mainStyle else subStyle,
                        textAlign = textAlign,
                        modifier = Modifier.padding(
                            start = if (dotLeft) indent else 0.dp,
                            end = if (dotLeft) 0.dp else indent,
                        ),
                    )
                }
            }
        }
    }
}

/** 状态浮窗里的一行：主行亮而粗，副行小一号、淡一点。 */
private class HudText(val text: String, val primary: Boolean)

/** 状态浮窗的行高（主字号的倍数）：三行上下节奏一致，不再挤在一起。 */
private const val HUD_LINE_HEIGHT = 1.9f

private fun dotColor(stats: Stats): Color {
    val ms = stats.latencyMs
    if (ms < 0) return Color(0xFF3DBE6E)
    return when {
        ms <= 18 -> Color(0xFF3DBE6E)
        ms <= 40 -> Color(0xFFF2C14E)
        else -> Color(0xFFE5484D)
    }
}

@Composable
private fun HudDot(scale: Float, alpha: Float, color: Color, modifier: Modifier = Modifier) {
    Box(
        modifier
            .size(6.8.dp * scale)
            .clip(CircleShape)
            .background(color.copy(alpha = alpha)),
    )
}

internal fun hudLine1(stats: Stats): String {
    val size = if (stats.width > 0) String.format(Locale.US, "%d × %d", stats.width, stats.height) else "—"
    val shown = if (stats.shownFps > 0) stats.shownFps else stats.streamFps.toDouble()
    var s = size
    if (shown > 0) s += String.format(Locale.US, " · 显示 %.0f fps", shown)
    if (stats.streamFps > shown + 1.0) s += String.format(Locale.US, "（收 %.0f）", stats.streamFps)
    if (stats.screenHz > 0) s += String.format(Locale.US, "（屏 %.0f Hz）", stats.screenHz)
    return s
}

internal fun hudRateLine(stats: Stats, state: DxState): String {
    var s = ""
    if (state.hudBitrate) {
        s = if (stats.mbps > 0) String.format(Locale.US, "%.2f Mbps", stats.mbps) else "— Mbps"
    }
    if (state.hudLatency && stats.latencyMs >= 0) {
        if (s.isNotEmpty()) s += " · "
        s += String.format(Locale.US, "%.0f ms", stats.latencyMs)
    }
    return s
}

@Composable
private fun GearButton(state: DxState, modifier: Modifier = Modifier) {
    val size = gearSizeDp(state.gearSize)
    Box(
        modifier
            .size(size)
            .clip(CircleShape)
            .background(Color(0x99000000))
            .clickable { state.panelOpen = true },
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icons.Outlined.Tune, contentDescription = "投屏设置", tint = Color.White, modifier = Modifier.size(size * 0.5f))
    }
}

/** 设置按钮层：默认在右上角，可以拖着走；锁定后只能点击，位置保持不动。 */
@Composable
private fun GearLayer(state: DxState, controller: DxController) {
    val density = LocalDensity.current
    val padPx = with(density) { 16.dp.roundToPx() }
    BoxWithConstraints(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        val w = constraints.maxWidth
        val h = constraints.maxHeight
        val sizePx = with(density) { gearSizeDp(state.gearSize).roundToPx() }
        val (gx, gy) = gearTopLeftPx(state, w, h, sizePx, padPx)
        GearButton(
            state,
            Modifier
                .offset { IntOffset(gx, gy) }
                .pointerInput(state.gearLocked, w, h, sizePx) {
                    if (state.gearLocked) return@pointerInput
                    var cx = 0f
                    var cy = 0f
                    detectDragGestures(
                        onDragStart = {
                            val (sx, sy) = gearTopLeftPx(state, w, h, sizePx, padPx)
                            cx = sx + sizePx / 2f
                            cy = sy + sizePx / 2f
                        },
                        onDrag = { change, amount ->
                            change.consume()
                            cx = (cx + amount.x).coerceIn(sizePx / 2f, (w - sizePx / 2f).coerceAtLeast(sizePx / 2f))
                            cy = (cy + amount.y).coerceIn(sizePx / 2f, (h - sizePx / 2f).coerceAtLeast(sizePx / 2f))
                            controller.setGearAnchor(if (w > 0) cx / w else 0.5f, if (h > 0) cy / h else 0.5f)
                        },
                        onDragEnd = { controller.commitGearAnchor() },
                        onDragCancel = { controller.commitGearAnchor() },
                    )
                },
        )
    }
}

@Composable
private fun CenterMessage(title: String, lines: List<String>) {
    Column(Modifier.padding(horizontal = 32.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(title, color = Color.White, style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        lines.forEach {
            Text(it, color = Color.White.copy(alpha = 0.75f), style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center)
        }
    }
}

@Composable
private fun ReconnectCard(state: DxState, controller: DxController) {
    Column(
        Modifier
            .clip(RoundedCornerShape(28.dp))
            .background(Color(0xF7141A22))
            .padding(horizontal = 32.dp, vertical = 28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text("连接断开了", color = Color.White, style = MaterialTheme.typography.headlineSmall)
        Spacer(Modifier.height(6.dp))
        Text(
            "与 ${state.peerLabel} 的连接暂时中断，正在重连…",
            color = Color.White.copy(alpha = 0.78f),
            style = MaterialTheme.typography.bodyMedium,
        )
        Spacer(Modifier.height(4.dp))
        Text(
            "电脑会保留画面 ${state.reconnectSeconds} 秒，也可以立即重连",
            color = Color.White.copy(alpha = 0.55f),
            style = MaterialTheme.typography.bodySmall,
        )
        Spacer(Modifier.height(20.dp))
        Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(12.dp)) {
            Button(
                onClick = { controller.reconnectNow() },
                colors = ButtonDefaults.buttonColors(containerColor = Color.White, contentColor = Color(0xFF10161E)),
            ) { Text("重新连接") }
            OutlinedButton(
                onClick = { controller.disconnectNow() },
                colors = ButtonDefaults.outlinedButtonColors(contentColor = Color.White),
                border = BorderStroke(1.dp, Color.White.copy(alpha = 0.4f)),
            ) { Text("断开") }
        }
    }
}
