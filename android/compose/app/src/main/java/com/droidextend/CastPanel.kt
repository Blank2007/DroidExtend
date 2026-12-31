package com.droidextend

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

/**
 * 投屏设置：右下角的紧凑小窗口（和旧版一样 380dp 宽、距右下角 16dp），
 * 主画面留在后面。点窗口外、✕ 或返回键都能关掉。
 */
@Composable
fun CastPanel(state: DxState, controller: DxController) {
    var forgetTarget by remember { mutableStateOf<LanClient.Paired?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        Box(
            Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = 0.45f))
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) { state.panelOpen = false },
        )
        val panelWidth = minOf(380.dp, maxWidth - 32.dp)
        AnimatedVisibility(
            visible = state.panelOpen,
            enter = slideInVertically(tween(if (state.anim) 220 else 0)) { it / 7 },
            exit = slideOutVertically(tween(if (state.anim) 150 else 0)) { it / 9 },
            modifier = Modifier.align(Alignment.BottomEnd).padding(16.dp),
        ) {
            Surface(
                modifier = Modifier
                    .width(panelWidth)
                    .heightIn(max = maxHeight - 32.dp)
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                    ) { },
                shape = RoundedCornerShape(20.dp),
                color = MaterialTheme.colorScheme.surface,
                tonalElevation = 3.dp,
                shadowElevation = 10.dp,
            ) {
                Column(Modifier.padding(start = 14.dp, end = 14.dp, top = 6.dp, bottom = 8.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text("投屏设置", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                        Spacer(Modifier.width(8.dp))
                        LinkBadge(state)
                        Spacer(Modifier.weight(1f))
                        IconButton(onClick = { state.panelOpen = false }, modifier = Modifier.size(36.dp)) {
                            Icon(Icons.Outlined.Close, contentDescription = "关闭", modifier = Modifier.size(20.dp))
                        }
                    }
                    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
                        StatusCard(state)
                        Spacer(Modifier.height(8.dp))
                        PanelLabel("连接方式")
                        SegmentRow(
                            options = listOf("有线", "无线"),
                            selected = if (state.linkMode == LinkMode.Usb) 0 else 1,
                        ) { i ->
                            val next = if (i == 0) LinkMode.Usb else LinkMode.Wifi
                            controller.setLinkMode(next)
                        }
                        Spacer(Modifier.height(8.dp))
                        if (state.linkMode == LinkMode.Usb) {
                            Text(
                                "用 USB 数据线连接电脑并开启 USB 调试，电脑端会自动把画面和触摸送到这台手机。",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(start = 2.dp, end = 2.dp, top = 2.dp, bottom = 2.dp),
                            )
                        } else {
                            WirelessBlock(state, controller) { forgetTarget = it }
                        }
                        Spacer(Modifier.height(8.dp))
                        PanelLabel("画面", top = 6)
                        PanelCard {
                            PanelSwitch("显示状态浮窗", state.showHud) { controller.setShowHud(it) }
                            HorizontalDivider(Modifier.padding(vertical = 2.dp))
                            PanelSwitch("让画面铺满屏幕", state.fillScreen) { controller.setFill(it) }
                        }
                        Spacer(Modifier.height(8.dp))
                        PanelLabel("屏幕方向", top = 6)
                        SegmentRow(listOf("自动", "横屏", "竖屏"), state.orientation) { controller.setOrientation(it) }
                        Spacer(Modifier.height(8.dp))
                    }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                        TextButton(
                            onClick = {
                                state.panelOpen = false
                                state.licencesOpen = false
                                state.settingsTab = SettingsTab.General
                                state.screen = Screen.Settings
                            },
                        ) { Text("更多设置 ›") }
                    }
                }
            }
        }
    }

    forgetTarget?.let { p ->
        val name = p.pcName?.takeIf { it.isNotBlank() } ?: p.pcId
        AlertDialog(
            onDismissRequest = { forgetTarget = null },
            title = { Text("忘记这台电脑？") },
            text = {
                Text("「$name」(${p.ip})\n忘记后需要重新配对才能再次无线连接。")
            },
            confirmButton = {
                TextButton(onClick = {
                    forgetTarget = null
                    controller.forgetPaired(p.pcId)
                }) { Text("忘记") }
            },
            dismissButton = { TextButton(onClick = { forgetTarget = null }) { Text("取消") } },
        )
    }

    state.linkSwitchAsk?.let { target ->
        val name = if (target == LinkMode.Usb) "有线" else "无线"
        AlertDialog(
            onDismissRequest = { controller.cancelLinkSwitchAsk() },
            title = { Text("切换到${name}连接？") },
            text = {
                Text("正在投屏。切换后会断开当前画面，并按${name}重新等待电脑端连接。")
            },
            confirmButton = {
                TextButton(onClick = { controller.confirmLinkSwitchAsk() }) { Text("切换") }
            },
            dismissButton = {
                TextButton(onClick = { controller.cancelLinkSwitchAsk() }) { Text("取消") }
            },
        )
    }
}

private fun linkLabel(state: DxState): String = when (state.castState) {
    CastState.Waiting, CastState.Disconnected -> "未连接"
    else -> if (state.linkMode == LinkMode.Usb) "有线 · USB" else "无线 · Wi‑Fi"
}

@Composable
private fun LinkBadge(state: DxState) {
    val cs = MaterialTheme.colorScheme
    Box(
        Modifier
            .clip(RoundedCornerShape(50))
            .background(cs.secondaryContainer)
            .padding(horizontal = 8.dp, vertical = 2.dp),
    ) {
        Text(linkLabel(state), style = MaterialTheme.typography.labelMedium, color = cs.onSecondaryContainer)
    }
}

@Composable
private fun PanelLabel(text: String, top: Int = 10) {
    Text(
        text,
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(start = 2.dp, top = top.dp, bottom = 6.dp),
    )
}

@Composable
private fun PanelCard(
    container: Color = MaterialTheme.colorScheme.surfaceContainerHigh,
    content: @Composable ColumnScope.() -> Unit,
) {
    Surface(
        shape = RoundedCornerShape(14.dp),
        color = container,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), content = content)
    }
}

@Composable
private fun PanelSwitch(title: String, checked: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    val cs = MaterialTheme.colorScheme
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(enabled = enabled) { onChange(!checked) }
            .padding(vertical = 1.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            title,
            style = MaterialTheme.typography.bodyLarge,
            color = if (enabled) cs.onSurface else cs.onSurfaceVariant.copy(alpha = 0.6f),
            modifier = Modifier.weight(1f),
        )
        Switch(checked = checked, onCheckedChange = onChange, enabled = enabled)
    }
}

@Composable
private fun PanelButton(text: String, primary: Boolean = false, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    Box(
        Modifier
            .height(32.dp)
            .clip(RoundedCornerShape(50))
            .background(if (primary) cs.primary else cs.surfaceContainerHighest)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            style = MaterialTheme.typography.labelMedium,
            color = if (primary) cs.onPrimary else cs.onSurface,
        )
    }
}

@Composable
private fun StatusCard(state: DxState) {
    val cs = MaterialTheme.colorScheme
    val title = when (state.castState) {
        CastState.Streaming -> "投屏中"
        CastState.Waiting -> "等待电脑端…"
        CastState.Disconnected -> "已断开连接"
        CastState.Reconnecting -> "正在重连…"
    }
    val sub = when (state.castState) {
        CastState.Streaming -> {
            val line = hudLine1(state.stats)
            val rate = hudRateLine(state.stats, state)
            if (rate.isNotEmpty()) "$line · $rate" else line
        }
        CastState.Waiting -> if (state.linkMode == LinkMode.Wifi) "在电脑端点「连接」或「开始投屏」" else "在电脑端点「开始投屏」"
        CastState.Disconnected -> "电脑已停止投屏"
        CastState.Reconnecting -> "与 ${state.peerLabel} 的连接断开了，正在重连…（${state.reconnectSeconds} 秒）"
    }
    val dot = when (state.castState) {
        CastState.Streaming -> Color(0xFF3DBE6E)
        CastState.Reconnecting -> Color(0xFFF2C14E)
        else -> cs.outline
    }
    Surface(
        shape = RoundedCornerShape(14.dp),
        color = cs.surfaceContainerHigh,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(8.dp).clip(CircleShape).background(dot))
                Spacer(Modifier.width(8.dp))
                Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                Spacer(Modifier.weight(1f))
                Text(linkLabel(state), style = MaterialTheme.typography.labelMedium, color = cs.primary)
            }
            Spacer(Modifier.height(2.dp))
            Text(sub, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
        }
    }
}

@Composable
private fun WirelessBlock(state: DxState, controller: DxController, onForget: (LanClient.Paired) -> Unit) {
    val cs = MaterialTheme.colorScheme
    PanelLabel("已配对电脑", top = 4)
    if (state.pairedList.isNotEmpty()) {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            state.pairedList.forEach { p ->
                PanelCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(
                                p.pcName?.takeIf { it.isNotBlank() } ?: p.pcId,
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text("${p.ip} · 已信任", style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
                        }
                        Box(
                            Modifier
                                .size(7.dp)
                                .clip(CircleShape)
                                .background(if (p.online) Color(0xFF3DBE6E) else cs.outline),
                        )
                        Spacer(Modifier.width(5.dp))
                        Text(if (p.online) "在线" else "离线", style = MaterialTheme.typography.labelMedium, color = cs.onSurfaceVariant)
                    }
                    Spacer(Modifier.height(8.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (p.connected) {
                            PanelButton("断开") { controller.disconnectPaired(p.pcId) }
                        }
                        PanelButton("忘记") { onForget(p) }
                    }
                }
            }
        }
        Spacer(Modifier.height(4.dp))
        Text(
            "在电脑端点「连接」，这台手机就会自动连上。",
            style = MaterialTheme.typography.bodySmall,
            color = cs.onSurfaceVariant,
            modifier = Modifier.padding(start = 2.dp),
        )
    } else {
        PanelCard {
            Text(
                "还没有配对的电脑。在电脑端发起配对后，这台手机会弹出窗口让你输入配对码。",
                style = MaterialTheme.typography.bodySmall,
                color = cs.onSurfaceVariant,
            )
        }
    }
    PanelLabel("手动添加电脑地址", top = 10)
    Row(verticalAlignment = Alignment.CenterVertically) {
        OutlinedTextField(
            value = state.manualAddress,
            onValueChange = { state.manualAddress = it },
            modifier = Modifier.weight(1f),
            placeholder = { Text("IP 或 IP:端口", style = MaterialTheme.typography.bodySmall) },
            singleLine = true,
            textStyle = MaterialTheme.typography.bodyMedium,
            shape = RoundedCornerShape(12.dp),
        )
        Spacer(Modifier.width(6.dp))
        PanelButton("添加", primary = true) {
            if (state.manualAddress.isNotBlank()) controller.addManualTarget(state.manualAddress)
        }
    }
    if (state.manualList.isNotEmpty()) {
        Spacer(Modifier.height(6.dp))
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            state.manualList.forEach { m ->
                PanelCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text("${m.host}:${m.port}", style = MaterialTheme.typography.titleSmall)
                            Text(
                                if (m.discovered) (m.name ?: "已发现这台电脑") else "尚未发现这台电脑",
                                style = MaterialTheme.typography.bodySmall,
                                color = cs.onSurfaceVariant,
                            )
                        }
                        PanelButton("删除") { controller.removeManualTarget(m.host, m.port) }
                    }
                }
            }
        }
    }
    Spacer(Modifier.height(8.dp))
    Text(
        if (state.lanPort > 0) "● 正在监听 UDP ${state.lanPort}"
        else if (state.lanError.isNotEmpty()) "● ${state.lanError}"
        else "● 未在监听",
        style = MaterialTheme.typography.labelMedium,
        color = cs.onSurfaceVariant,
        modifier = Modifier.padding(start = 2.dp),
    )
}
