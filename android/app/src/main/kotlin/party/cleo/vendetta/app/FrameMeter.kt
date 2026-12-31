package party.cleo.vendetta.app

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.PowerManager
import android.os.SystemClock
import android.view.Choreographer
import android.view.View
import java.util.Collections
import java.util.Locale
import java.util.WeakHashMap
import kotlin.math.roundToInt
import party.cleo.vendetta.core.FrameReport
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogOption
import party.cleo.vendetta.core.reportFrames
import party.cleo.vendetta.core.writeLogDetail

/** Shows at the top of the screen how many frames were drawn in the last second, and writes to the log where many were dropped. Each window draws it, because none is above all others. */
// parity: app.frames, settings.log-details
object FrameMeter : Choreographer.FrameCallback {
    /** Each lives as long as its window. */
    private val meters = Collections.newSetFromMap(WeakHashMap<Meter, Boolean>())
    private var last = 0L
    private val waits = mutableListOf<Double>()
    /** Until when the last drop stays, as nobody can read it in a second. */
    private var staysUntil = 0L
    private var report: FrameReport? = null

    private var isRunning = false
    /** Whether it is on the screen, and not only in the log. */
    private var isShown = false
    /** Nothing is drawn while the app isn't on the screen, so nothing is measured or asked for either. */
    var isAway = true
        set(value) {
            field = value
            startOver()
        }

    fun set(isShown: Boolean, isLogged: Boolean) {
        this.isShown = isShown
        if (!isShown) report = null
        meters.forEach { it.invalidateSelf() }
        val runs = isShown || isLogged
        if (runs == isRunning) return
        isRunning = runs
        startOver()
    }
    private fun startOver() {
        last = 0
        waits.clear()
        Choreographer.getInstance().removeFrameCallback(this)
        if (isRunning && !isAway) Choreographer.getInstance().postFrameCallback(this)
    }

    /** The window that `root` fills. */
    fun add(root: View) {
        if (meters.none { it.root === root }) meters += Meter(root)
    }

    override fun doFrame(time: Long) {
        if (!isRunning || isAway) return
        Choreographer.getInstance().postFrameCallback(this)
        if (last > 0) waits += (time - last) / 1e6
        last = time
        if (waits.sum() < 1000) return
        val new = reportFrames(waits)
        waits.clear()
        new.logMessage?.let(::log)
        if (!isShown) return
        if (new.isSlow) staysUntil = time + 3_000_000_000 else if (time < staysUntil) return
        report = new
        meters.forEach { it.invalidateSelf() }
    }

    /** With where the user was and what they did, as far as the app knows. */
    private fun log(message: String) {
        val facts = mutableListOf<String>()
        val details = mutableListOf<String>()
        val app = VendettaApp.context.model?.getOrNull()
        val reader = app?.reader
        if (reader != null) facts += "in the reader on page ${reader.page + 1}, ${reader.mode.name.lowercase()}" else TouchLog.screen?.let { details += "screen “$it”" }
        if (app?.sheet != null) facts += "a sheet is open"
        TouchLog.lastTouch?.let { (label, time) ->
            val seconds = (SystemClock.uptimeMillis() - time) / 1000.0
            if (seconds > 10) return@let
            facts += "last touch %.1f s before".format(Locale.ROOT, seconds)
            if (label != null) details += "touched “$label”"
        }
        facts += "${Runtime.getRuntime().run { maxMemory() - totalMemory() + freeMemory() } / 1_000_000} MB of memory left"
        val power = VendettaApp.context.getSystemService(PowerManager::class.java)
        if (power.isPowerSaveMode) facts += "Battery Saver"
        if (Build.VERSION.SDK_INT >= 29 && power.currentThermalStatus >= PowerManager.THERMAL_STATUS_SEVERE) facts += "the device is hot"
        writeLogDetail(LogOption.FRAMES, LogArea.APP, "$message. ${facts.joinToString()}", details.takeIf { it.isNotEmpty() }?.joinToString(prefix = ", "))
    }

    private class Meter(val root: View) : Drawable() {
        private val density = root.resources.displayMetrics.density
        private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            textSize = 11 * density
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
            textAlign = Paint.Align.CENTER
        }
        private val background = Paint(Paint.ANTI_ALIAS_FLAG)

        init {
            root.overlay.add(this)
            root.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> place() }
            place()
        }
        private fun place() {
            val (middle, reach) = root.width / 2 to (100 * density).roundToInt()
            setBounds(middle - reach, 0, middle + reach, (24 * density).roundToInt())
        }

        override fun draw(canvas: Canvas) {
            val report = report ?: return
            val (middle, half) = bounds.exactCenterX() to text.measureText(report.text) / 2 + 7 * density
            background.color = if (report.isSlow) 0xffd32f2f.toInt() else 0xb3000000.toInt()
            canvas.drawRoundRect(middle - half, 5 * density, middle + half, 21 * density, 8 * density, 8 * density, background)
            canvas.drawText(report.text, middle, 17 * density, text)
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(filter: ColorFilter?) {}
        @Deprecated("Deprecated in Java")
        override fun getOpacity() = PixelFormat.TRANSLUCENT
    }
}
