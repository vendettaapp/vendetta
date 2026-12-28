package party.cleo.vendetta.widgets

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Shader
import android.os.Build
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.core.graphics.createBitmap
import androidx.core.net.toUri
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.size.Scale
import coil3.toBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Demo
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.WidgetContent
import party.cleo.vendetta.core.WidgetKind
import party.cleo.vendetta.core.WidgetSeries
import party.cleo.vendetta.design.Palette

/** What was read last, to go on with. */
class ReadingWidget : SeriesWidget()
/** Series that have chapters to read. */
class NewChaptersWidget : SeriesWidget()

abstract class SeriesWidget : AppWidgetProvider() {
    // After the phone started, and when one is new.
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = draw()
    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle?) = draw()

    private fun draw() {
        val pending = goAsync()
        VendettaApp.context.scope.launch {
            // Otherwise the widget keeps its old content until the user opens the app.
            try { if (VendettaApp.context.canStartQuickly()) VendettaApp.context.start().onSuccess { Widgets.update(it) } } finally { pending.finish() }
        }
    }
}

/** Series on the home screen. What they show is the core's part. */
// parity: app.widgets
object Widgets {
    /** Sizes in dp: around everything, between covers, and of the text above and below covers at the default font size. */
    private const val PADDING = 14
    private const val GAP = 10
    private const val TITLE_HEIGHT = 28
    private const val CAPTION_HEIGHT = 36
    /** Enough for a chapter's number below a cover. */
    private const val MIN_COLUMN_WIDTH = 60

    /** For whenever something may have changed. */
    suspend fun update(app: AppModel) {
        // What is on the home screen is the user's own.
        if (Demo.isOn) return
        val context = VendettaApp.context
        val manager = AppWidgetManager.getInstance(context) ?: return
        failure {
            for ((type, kind) in listOf(ReadingWidget::class.java to WidgetKind.READING, NewChaptersWidget::class.java to WidgetKind.NEW_CHAPTERS)) {
                val ids = manager.getAppWidgetIds(ComponentName(context, type)).takeIf { it.isNotEmpty() } ?: continue
                val content = app.runInBackground { widget(app.tracker.id, kind) }
                for (id in ids) manager.updateAppWidget(id, draw(context, app, content, manager.getAppWidgetOptions(id)))
            }
        }?.let { Logbook.add(LogLevel.WARNING, LogArea.APP, "The widgets couldn't be updated: ${it.logText}") }
    }

    private suspend fun draw(context: Context, app: AppModel, content: WidgetContent, options: Bundle): RemoteViews {
        // As it is when the phone stands upright.
        val width = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250) - 2 * PADDING
        val height = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 160) - 2 * PADDING
        val showsTitle = height >= 120
        val fontScale = context.resources.configuration.fontScale
        val textHeight = ((CAPTION_HEIGHT + if (showsTitle) TITLE_HEIGHT else 0) * fontScale).toInt()
        val coverHeight = (height - textHeight).coerceIn(40, 220)
        val coverWidth = coverHeight * 2 / 3
        val columnWidth = maxOf(coverWidth, (MIN_COLUMN_WIDTH * fontScale).toInt())
        val count = ((width + GAP) / (columnWidth + GAP)).coerceIn(1, 8)
        val shown = content.series.take(count)
        val covers = coroutineScope { shown.map { async { cover(context, it.cover, coverWidth, coverHeight) } }.awaitAll() }

        val colors = Colors(Palette.forTracker(app.tracker, false), Palette.forTracker(app.tracker, true), context)
        return RemoteViews(context.packageName, R.layout.widget).apply {
            colors.set(this, R.id.back, "setColorFilter") { it.card }
            setTextViewText(R.id.title, content.title)
            colors.set(this, R.id.title, "setTextColor") { it.text }
            setViewVisibility(R.id.title, if (showsTitle) View.VISIBLE else View.GONE)
            setTextViewText(R.id.empty, content.emptyText.takeIf { shown.isEmpty() })
            colors.set(this, R.id.empty, "setTextColor") { it.muted }
            setOnClickPendingIntent(android.R.id.background, open(context, "vendetta://library"))
            removeAllViews(R.id.series)
            // Empty ones keep the others as small as they would be next to more.
            if (shown.isNotEmpty()) for (index in 0 until count) addView(R.id.series, seriesView(context, shown.getOrNull(index), covers.getOrNull(index), colors))
        }
    }

    private fun seriesView(context: Context, series: WidgetSeries?, cover: Bitmap?, colors: Colors) = RemoteViews(context.packageName, R.layout.widget_series).apply {
        if (series == null) return@apply setViewVisibility(R.id.item, View.INVISIBLE)
        if (cover != null) setImageViewBitmap(R.id.cover, cover) else {
            setImageViewResource(R.id.cover, R.drawable.widget_cover)
            colors.set(this, R.id.cover, "setColorFilter") { it.fill }
        }
        setTextViewText(R.id.name, series.title)
        colors.set(this, R.id.name, "setTextColor") { it.text }
        setTextViewText(R.id.line, series.subtitle)
        colors.set(this, R.id.line, "setTextColor") { it.muted }
        setOnClickPendingIntent(R.id.item, open(context, series.link))
    }

    private fun open(context: Context, address: String) = PendingIntent.getActivity(
        context, 0, Intent(Intent.ACTION_VIEW, address.toUri(), context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /** With round corners, which a widget can't give it. */
    private suspend fun cover(context: Context, address: String?, width: Int, height: Int): Bitmap? {
        val density = context.resources.displayMetrics.density
        val (w, h) = (width * density).toInt() to (height * density).toInt()
        val request = ImageRequest.Builder(context).data(address ?: return null).size(w, h).scale(Scale.FILL).allowHardware(false).build()
        // Android waits only a few seconds for a widget.
        val found = withTimeoutOrNull(5000) { SingletonImageLoader.get(context).execute(request) as? SuccessResult } ?: return null
        return withContext(Dispatchers.Default) {
            val from = found.image.toBitmap()
            val scale = maxOf(w.toFloat() / from.width, h.toFloat() / from.height)
            val shader = BitmapShader(from, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply {
                setLocalMatrix(Matrix().apply {
                    setScale(scale, scale)
                    postTranslate((w - from.width * scale) / 2, (h - from.height * scale) / 2)
                })
            }
            createBitmap(w, h).also {
                val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply { this.shader = shader }
                Canvas(it).drawRoundRect(0f, 0f, w.toFloat(), h.toFloat(), 8 * density, 8 * density, paint)
            }
        }
    }

    /** The theme's, which newer versions of Android change with the time of day by themselves. */
    private class Colors(val light: Palette, val dark: Palette, context: Context) {
        private val isDark = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        fun set(views: RemoteViews, id: Int, method: String, color: (Palette) -> Color) {
            if (Build.VERSION.SDK_INT >= 31) views.setColorInt(id, method, color(light).toArgb(), color(dark).toArgb())
            else views.setInt(id, method, color(if (isDark) dark else light).toArgb())
        }
    }
}
