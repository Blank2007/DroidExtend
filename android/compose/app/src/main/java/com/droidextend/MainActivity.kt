package com.droidextend

import android.content.Intent
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

class MainActivity : ComponentActivity() {
    private lateinit var state: DxState
    private lateinit var controller: DxController

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        hideSystemBars()
        state = DxState()
        controller = DxController(this, state)
        controller.onCreate()
        setContent { DxApp(state, controller) }
    }

    override fun onResume() {
        super.onResume()
        controller.onResume()
    }

    override fun onPause() {
        super.onPause()
        controller.onPause()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        controller.onNewIntent(intent)
    }

    override fun onDestroy() {
        controller.onDestroy()
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        controller.onConfigurationChanged()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) hideSystemBars()
    }

    /** 强制全屏：隐藏状态栏与导航栏；从屏幕边缘滑动可以临时唤出。 */
    private fun hideSystemBars() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        val c = WindowInsetsControllerCompat(window, window.decorView)
        c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        c.hide(WindowInsetsCompat.Type.systemBars())
    }
}

/** 入口：主画面 + 投屏设置 + 配对弹窗 + 设置窗口。 */
@Composable
fun DxApp(state: DxState, controller: DxController) {
    val dark = when (state.themeMode) {
        1 -> false
        2 -> true
        else -> isSystemInDarkTheme()
    }
    DxTheme(dark = dark, dynamic = state.dynamicColor) {
        val dur = if (state.anim) 220 else 0
        val exitDur = if (state.anim) 150 else 0
        val enter = tween<Float>(dur)
        val exit = tween<Float>(exitDur)
        Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface)) {
            MainScreen(state, controller)
            AnimatedVisibility(
                visible = state.panelOpen,
                enter = fadeIn(enter),
                exit = fadeOut(exit),
            ) { CastPanel(state, controller) }
            AnimatedVisibility(
                visible = state.pairOpen,
                enter = fadeIn(enter) + scaleIn(enter, initialScale = 0.92f),
                exit = fadeOut(exit) + scaleOut(exit, targetScale = 0.96f),
            ) { PairDialog(state, controller) }
            AnimatedVisibility(
                visible = state.screen == Screen.Settings,
                enter = fadeIn(enter) + scaleIn(enter, initialScale = 0.94f),
                exit = fadeOut(exit) + scaleOut(exit, targetScale = 0.97f),
            ) { SettingsWindow(state, controller) }
            AnimatedVisibility(
                visible = state.linkPrompt != null,
                enter = fadeIn(enter) + scaleIn(enter, initialScale = 0.92f),
                exit = fadeOut(exit) + scaleOut(exit, targetScale = 0.96f),
            ) { LinkSwitchDialog(state, controller) }
            AnimatedVisibility(
                visible = state.updatePrompt != null,
                enter = fadeIn(enter) + scaleIn(enter, initialScale = 0.92f),
                exit = fadeOut(exit) + scaleOut(exit, targetScale = 0.96f),
            ) { UpdateDialog(state, controller) }
            AnimatedVisibility(
                visible = state.privacyPrompt,
                enter = fadeIn(enter),
                exit = fadeOut(exit),
            ) { PrivacyDialog(controller) }
        }
    }
}
