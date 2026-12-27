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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

/** 手机端配对弹窗：电脑发起配对后显示 6 位配对码，用户只需在电脑上输入。 */
@Composable
fun PairDialog(state: DxState, controller: DxController) {
    val cs = MaterialTheme.colorScheme
    LaunchedEffect(Unit) {
        while (true) {
            delay(500)
            controller.tickPairing()
        }
    }
    BackHandler { controller.cancelPairing() }
    Box(
        Modifier
            .fillMaxSize()
            .background(Color(0xCC000000))
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
            ) { controller.cancelPairing() }
            .padding(20.dp),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            shape = RoundedCornerShape(28.dp),
            color = cs.surfaceContainerHigh,
            modifier = Modifier
                .width(380.dp)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) { },
        ) {
            Column(Modifier.padding(24.dp)) {
                Text("配对请求", style = MaterialTheme.typography.labelLarge, color = cs.primary)
                Spacer(Modifier.height(8.dp))
                Text("${state.pairPcName} 请求配对", style = MaterialTheme.typography.headlineSmall)
                Spacer(Modifier.height(18.dp))
                Text(
                    "在电脑上输入下面的 6 位配对码",
                    style = MaterialTheme.typography.bodyMedium,
                    color = cs.onSurfaceVariant,
                )
                Spacer(Modifier.height(10.dp))
                Text(
                    formatCode(state.pairCode),
                    fontSize = 44.sp,
                    fontWeight = FontWeight.SemiBold,
                    fontFamily = FontFamily.Monospace,
                    letterSpacing = 2.sp,
                )
                Spacer(Modifier.height(6.dp))
                Text(
                    "剩余 ${state.pairSeconds} 秒",
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (state.pairSeconds <= 20) Color(0xFFF2C14E) else cs.onSurfaceVariant,
                )
                Spacer(Modifier.height(14.dp))
                Text(
                    "配对成功后，电脑会询问是否信任这台手机。",
                    style = MaterialTheme.typography.bodySmall,
                    color = cs.onSurfaceVariant,
                )
                Spacer(Modifier.height(20.dp))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    DxButton("取消") { controller.cancelPairing() }
                }
            }
        }
    }
}

private fun formatCode(code: String): String =
    if (code.length == 6) "${code.substring(0, 3)} ${code.substring(3)}" else code
