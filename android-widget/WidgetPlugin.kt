package com.vibe.player
import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.webkit.WebView
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg class WState { var title: String = ""; var artist: String = ""; var playing: Boolean = false }

@TauriPlugin
class WidgetPlugin(private val a: Activity) : Plugin(a) {
    override fun load(webView: WebView) {
        WidgetBus.onAction = { act -> trigger("widget", JSObject().put("a", act)) }
    }
    @Command fun update(inv: Invoke) {
        val s = inv.parseArgs(WState::class.java)
        a.getSharedPreferences("vibe", 0).edit().putString("title", s.title).putString("artist", s.artist).putBoolean("playing", s.playing).apply()
        val m = AppWidgetManager.getInstance(a)
        m.getAppWidgetIds(ComponentName(a, NowPlayingWidget::class.java)).forEach { m.updateAppWidget(it, NowPlayingWidget.build(a)) }
        inv.resolve()
    }
}
