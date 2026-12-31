package com.droidextend

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

/**
 * 电脑请求的连接方式和手机当前的不一样（电脑走 USB，手机在无线；或反过来）：
 * 不默默切换，先在这里问一句。点「切换」才改连接方式并重建会话。
 */
@Composable
fun LinkSwitchDialog(state: DxState, controller: DxController) {
    val prompt = state.linkPrompt ?: return
    val cs = MaterialTheme.colorScheme
    val targetName = if (prompt.target == LinkMode.Usb) "有线" else "无线"
    val currentName = if (state.linkMode == LinkMode.Usb) "有线" else "无线"
    val via = if (prompt.target == LinkMode.Usb) "USB" else "Wi‑Fi"
    val who = if (prompt.pcId.isNotEmpty()) "电脑「${prompt.pcName}」正在" else "电脑正在"
    BackHandler { controller.dismissLinkPrompt() }
    Box(
        Modifier
            .fillMaxSize()
            .background(Color(0xCC000000))
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
            ) { controller.dismissLinkPrompt() }
            .padding(20.dp),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            shape = RoundedCornerShape(28.dp),
            color = cs.surfaceContainerHigh,
            modifier = Modifier
                .width(420.dp)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) { },
        ) {
            Column(Modifier.padding(24.dp)) {
                Text("连接方式不同", style = MaterialTheme.typography.labelLarge, color = cs.primary)
                Spacer(Modifier.height(8.dp))
                Text("切换到${targetName}连接？", style = MaterialTheme.typography.headlineSmall)
                Spacer(Modifier.height(14.dp))
                Text(
                    "${who}通过 $via 等待投屏，但这台手机当前使用的是${currentName}连接。" +
                        "要切换到${targetName}并连接吗？" +
                        (if (state.streaming) "切换会断开当前正在进行的投屏。" else ""),
                    style = MaterialTheme.typography.bodyMedium,
                    color = cs.onSurfaceVariant,
                )
                Spacer(Modifier.height(22.dp))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    DxButton("保持${currentName}") { controller.dismissLinkPrompt() }
                    Spacer(Modifier.width(8.dp))
                    DxButton("切换到${targetName}", primary = true) { controller.confirmLinkSwitch() }
                }
            }
        }
    }
}
