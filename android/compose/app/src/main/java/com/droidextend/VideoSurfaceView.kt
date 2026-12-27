package com.droidextend

import android.content.Context
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView

/** 解码输出用的 SurfaceView：把生命周期、尺寸和触摸事件转给 DxController。 */
class VideoSurfaceView(context: Context, private val controller: DxController) :
    SurfaceView(context), SurfaceHolder.Callback {

    init {
        holder.addCallback(this)
        controller.attachSurfaceView(this)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        controller.onSurfaceCreated(holder)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        controller.onSurfaceChanged(holder)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        controller.onSurfaceDestroyed()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        controller.onViewSize(w, h)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean = controller.handleTouch(event)
}
