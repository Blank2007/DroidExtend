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
import androidx.compose.foundation.layout.widthIn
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
 * 自动检查（打开应用 / 连接成功时）发现有新版本时弹的提示。
 * 和设置页的更新卡片是同一套 Compose 样式，不再是系统 AlertDialog。
 * 「暂不更新」只收起提示；「去更新」跳到 设置 › 关于 的更新卡片。
 */
@Composable
fun UpdateDialog(state: DxState, controller: DxController) {
    val info = state.updatePrompt ?: return
    val cs = MaterialTheme.colorScheme
    BackHandler { controller.dismissUpdatePrompt() }
    Box(
        Modifier
            .fillMaxSize()
            .background(Color(0xCC000000))
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
            ) { controller.dismissUpdatePrompt() }
            .padding(20.dp),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            shape = RoundedCornerShape(28.dp),
            color = cs.surfaceContainerHigh,
            modifier = Modifier
                .widthIn(max = 420.dp)
                .fillMaxWidth()
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) { },
        ) {
            Column(Modifier.padding(24.dp)) {
                Text("发现新版本", style = MaterialTheme.typography.labelLarge, color = cs.primary)
                Spacer(Modifier.height(8.dp))
                Text("v${info.version} 已经可以更新", style = MaterialTheme.typography.headlineSmall)
                Spacer(Modifier.height(14.dp))
                Text(
                    "当前版本 v${state.appVersion}，新版本 v${info.version} 已经可以更新。",
                    style = MaterialTheme.typography.bodyMedium,
                    color = cs.onSurfaceVariant,
                )
                if (state.updateMeta.isNotEmpty()) {
                    Spacer(Modifier.height(6.dp))
                    Text(
                        state.updateMeta,
                        style = MaterialTheme.typography.bodySmall,
                        color = cs.onSurfaceVariant,
                    )
                }
                Spacer(Modifier.height(22.dp))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    DxButton("暂不更新") { controller.dismissUpdatePrompt() }
                    Spacer(Modifier.width(8.dp))
                    DxButton("去更新", primary = true) { controller.acceptUpdatePrompt() }
                }
            }
        }
    }
}
