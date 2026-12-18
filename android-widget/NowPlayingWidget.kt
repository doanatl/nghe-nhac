package com.vibe.player
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews

object WidgetBus { var onAction: ((String) -> Unit)? = null }

class NowPlayingWidget : AppWidgetProvider() {
    override fun onUpdate(c: Context, m: AppWidgetManager, ids: IntArray) = ids.forEach { m.updateAppWidget(it, build(c)) }
    override fun onReceive(c: Context, i: Intent) {
        super.onReceive(c, i)
        i.getStringExtra("a")?.let { WidgetBus.onAction?.invoke(it) }
    }
    companion object {
        fun build(c: Context): RemoteViews {
            val p = c.getSharedPreferences("vibe", 0)
            val v = RemoteViews(c.packageName, R.layout.widget_now_playing)
            v.setTextViewText(R.id.title, p.getString("title", "Vibe"))
            v.setTextViewText(R.id.artist, p.getString("artist", "Chạm để mở"))
            v.setImageViewResource(R.id.play, if (p.getBoolean("playing", false)) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play)
            val fl = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            fun act(a: String, n: Int) = PendingIntent.getBroadcast(c, n, Intent(c, NowPlayingWidget::class.java).setAction(a).putExtra("a", a), fl)
            v.setOnClickPendingIntent(R.id.prev, act("prev", 1))
            v.setOnClickPendingIntent(R.id.play, act("play", 2))
            v.setOnClickPendingIntent(R.id.next, act("next", 3))
            v.setOnClickPendingIntent(R.id.info, PendingIntent.getActivity(c, 0, c.packageManager.getLaunchIntentForPackage(c.packageName), fl))
            return v
        }
    }
}
