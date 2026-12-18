package com.vibe.player
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.graphics.*
import android.util.Base64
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
            val c1 = p.getInt("c1", 0xFF3E7A2E.toInt()); val c2 = p.getInt("c2", 0xFF1B3314.toInt())
            val cov = p.getString("cover", "")?.takeIf { it.isNotEmpty() }?.let { val b = Base64.decode(it, Base64.DEFAULT); BitmapFactory.decodeByteArray(b, 0, b.size) }
            v.setImageViewBitmap(R.id.bg, gradient(c1, c2))
            v.setImageViewBitmap(R.id.vinyl, vinyl(cov, c1))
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
        private fun gradient(a: Int, b: Int): Bitmap {
            val w = 600; val h = 240
            val bm = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            val p = Paint(Paint.ANTI_ALIAS_FLAG)
            p.shader = LinearGradient(0f, 0f, w.toFloat(), h.toFloat(), a, b, Shader.TileMode.CLAMP)
            Canvas(bm).drawRoundRect(RectF(0f, 0f, w.toFloat(), h.toFloat()), 48f, 48f, p)
            return bm
        }
        private fun vinyl(cov: Bitmap?, col: Int): Bitmap {
            val s = 300; val m = s / 2f
            val bm = Bitmap.createBitmap(s, s, Bitmap.Config.ARGB_8888)
            val cv = Canvas(bm); val p = Paint(Paint.ANTI_ALIAS_FLAG)
            p.color = 0xFF111111.toInt(); cv.drawCircle(m, m, m, p)
            p.style = Paint.Style.STROKE; p.strokeWidth = 2f; p.color = 0x33FFFFFF
            cv.drawCircle(m, m, s * 0.42f, p); cv.drawCircle(m, m, s * 0.35f, p)
            p.style = Paint.Style.FILL
            val r = s * 0.30f
            if (cov != null) {
                val sc = Bitmap.createScaledBitmap(cov, (r * 2).toInt(), (r * 2).toInt(), true)
                val sh = BitmapShader(sc, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
                val mx = Matrix(); mx.setTranslate(m - r, m - r); sh.setLocalMatrix(mx)
                p.shader = sh; cv.drawCircle(m, m, r, p); p.shader = null
            } else { p.color = col; cv.drawCircle(m, m, r, p) }
            p.color = 0xFF111111.toInt(); cv.drawCircle(m, m, s * 0.035f, p)
            return bm
        }
    }
}
