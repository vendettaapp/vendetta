package party.cleo.vendetta.app

import android.animation.TimeInterpolator
import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.RadialGradient
import android.graphics.Shader
import android.graphics.drawable.Drawable
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.view.WindowManager
import android.view.animation.DecelerateInterpolator
import android.view.animation.OvershootInterpolator
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.node.RootForTest
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getAllSemanticsNodes
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.animation.doOnEnd
import androidx.core.view.children
import kotlin.math.hypot
import kotlin.math.roundToInt
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogOption
import party.cleo.vendetta.core.isRecording
import party.cleo.vendetta.core.writeLogDetail
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.settings.AppSettings

/** A drop of glass under every finger, to show in screenshots and recordings what is touched. Each window draws those that touch it, because none is above all others. */
// parity: app.touches
object TouchIndicators {
    private val indicators = mutableMapOf<Pair<View, Int>, TouchIndicator>()

    fun show(root: View, event: MotionEvent) {
        val at = event.actionIndex
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> down(root, event.getPointerId(at), event.getX(at), event.getY(at))
            MotionEvent.ACTION_MOVE -> for (i in 0 until event.pointerCount) move(root, event.getPointerId(i), event.getX(i), event.getY(i))
            MotionEvent.ACTION_POINTER_UP -> up(root, event.getPointerId(at))
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> for (i in 0 until event.pointerCount) up(root, event.getPointerId(i))
        }
    }

    internal fun down(root: View, finger: Int, x: Float, y: Float) {
        up(root, finger)
        TouchLog.down(root, finger, x, y)
        if (AppSettings.options.showsTouches) indicators[root to finger] = TouchIndicator(root, x, y)
    }
    internal fun move(root: View, finger: Int, x: Float, y: Float) {
        TouchLog.move(root, finger, x, y)
        indicators[root to finger]?.move(x, y)
    }
    internal fun up(root: View, finger: Int) {
        TouchLog.up(root, finger)
        indicators.remove(root to finger)?.fadeOut()
    }

    /** Somewhere in what a dialog shows, whose window isn't the activity's. */
    @Composable
    fun ShowInDialog() {
        val view = LocalView.current
        LaunchedEffect(view) {
            val window = generateSequence(view.parent) { it.parent }.filterIsInstance<DialogWindowProvider>().firstOrNull()?.window ?: return@LaunchedEffect
            // Otherwise Android 11 paints the bar of the system black above it.
            FrameMeter.add(window.decorView)
            window.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS)
            @Suppress("DEPRECATION") window.statusBarColor = Color.TRANSPARENT
            // The page behind it would turn into dots.
            if (isEink) window.setDimAmount(0f)
            val usual = window.callback
            if (usual !is Listener) window.callback = Listener(window, usual)
        }
    }
    private class Listener(private val window: Window, private val original: Window.Callback) : Window.Callback by original {
        override fun dispatchTouchEvent(event: MotionEvent): Boolean {
            show(window.decorView, event)
            return original.dispatchTouchEvent(event)
        }
    }
}

/** Writes down which screen opens and what is tapped there, if the user wants that in the log. */
// parity: settings.log-details
object TouchLog {
    private class Touch(val startX: Float, val startY: Float, val label: String?) {
        var x = startX
        var y = startY
    }
    private val touches = mutableMapOf<Pair<View, Int>, Touch>()

    /** The title of the last one that opened. */
    var screen: String? = null
        private set
    /** What was last touched, and when in uptime. */
    var lastTouch: Pair<String?, Long>? = null
        private set

    fun screenOpened(title: String) {
        screen = title
        writeLogDetail(LogOption.INTERFACE, LogArea.APP, "Screen", " “$title”")
    }

    fun down(root: View, finger: Int, x: Float, y: Float) {
        // What is tapped can be gone once the finger is.
        if (!isRecording(LogOption.INTERFACE) && !isRecording(LogOption.FRAMES)) return
        val label = label(root, Offset(x, y))
        lastTouch = label to SystemClock.uptimeMillis()
        touches[root to finger] = Touch(x, y, label)
    }
    fun move(root: View, finger: Int, x: Float, y: Float) {
        val touch = touches[root to finger] ?: return
        lastTouch = touch.label to SystemClock.uptimeMillis()
        touch.x = x
        touch.y = y
    }
    fun up(root: View, finger: Int) {
        val touch = touches.remove(root to finger) ?: return
        val isTap = hypot(touch.x - touch.startX, touch.y - touch.startY) < 12 * root.resources.displayMetrics.density
        val place = "${(touch.x / root.width.coerceAtLeast(1) * 100).roundToInt()}% from the left, ${(touch.y / root.height.coerceAtLeast(1) * 100).roundToInt()}% from the top"
        writeLogDetail(LogOption.INTERFACE, LogArea.APP, "${if (isTap) "Tapped" else "Dragged to"} $place", touch.label?.takeIf { isTap }?.let { " “$it”" })
    }

    /** What TalkBack would say about it. Never what is typed into a field. */
    private fun label(root: View, at: Offset): String? {
        val compose = generateSequence(listOf(root)) { views -> views.filterIsInstance<ViewGroup>().flatMap { it.children }.takeIf { it.isNotEmpty() } }.flatten().filterIsInstance<RootForTest>().firstOrNull() ?: return null
        val node = compose.semanticsOwner.getAllSemanticsNodes(mergingEnabled = true).filter { SemanticsActions.OnClick in it.config && it.boundsInWindow.contains(at) }.minByOrNull { it.boundsInWindow.run { width * height } } ?: return null
        val texts = node.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() + node.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }
        return texts.filter { it.isNotBlank() }.joinToString(", ").take(100).ifEmpty { null }
    }
}

/** For menus, which have a window that only Compose knows. */
fun Modifier.showTouchIndicators() = composed {
    val root = LocalView.current.rootView
    var place: LayoutCoordinates? = null
    onGloballyPositioned { place = it }.pointerInput(root) {
        awaitEachGesture {
            do {
                val changes = awaitPointerEvent(PointerEventPass.Initial).changes
                for (finger in changes) {
                    val at = place?.takeIf { it.isAttached }?.localToRoot(finger.position) ?: continue
                    val id = finger.id.value.toInt()
                    if (!finger.pressed) TouchIndicators.up(root, id) else if (!finger.previousPressed) TouchIndicators.down(root, id, at.x, at.y) else TouchIndicators.move(root, id, at.x, at.y)
                }
            } while (changes.any { it.pressed })
        }
    }
}

private class TouchIndicator(private val root: View, private var x: Float, private var y: Float) : Drawable() {
    private val density = root.resources.displayMetrics.density
    private val radius = 27 * density
    private val start = System.currentTimeMillis()
    private var size = 0.5f
    private var strength = 0f
    private var animator: ValueAnimator? = null

    private val shadow = gradient(radius * 1.35f, 0f to 0, 0.66f to 0, 0.72f to 0x40000000, 1f to 0)
    private val glass = gradient(radius, 0f to 0x2effffff, 0.7f to 0x3dffffff, 1f to 0x80ffffff.toInt())
    /** Darkens a little, so that it can be seen on a white page. */
    private val shade = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x2e606068 }
    /** Light falls on it from the upper left and shines through to the other side. */
    private val rim = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.5f * density
        shader = LinearGradient(-radius * 0.7f, -radius * 0.7f, radius * 0.7f, radius * 0.7f, intArrayOf(Color.WHITE, 0x40ffffff, 0xd9ffffff.toInt()), null, Shader.TileMode.CLAMP)
    }

    init {
        place()
        root.overlay.add(this)
        animate(1f, 1f, 260, OvershootInterpolator())
    }

    fun move(x: Float, y: Float) {
        invalidateSelf()
        this.x = x
        this.y = y
        place()
    }
    /** A quick tap is there to see for a moment, too. */
    fun fadeOut() {
        val wait = (180 - (System.currentTimeMillis() - start)).coerceAtLeast(0)
        root.postDelayed({ animate(0.6f, 0f, 200, DecelerateInterpolator()) { root.overlay.remove(this) } }, wait)
    }

    private fun animate(toSize: Float, toStrength: Float, time: Long, curve: TimeInterpolator, then: () -> Unit = {}) {
        animator?.cancel()
        val (fromSize, fromStrength) = size to strength
        animator = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = time
            interpolator = curve
            addUpdateListener {
                val done = it.animatedValue as Float
                size = fromSize + (toSize - fromSize) * done
                strength = (fromStrength + (toStrength - fromStrength) * done).coerceIn(0f, 1f)
                invalidateSelf()
            }
            doOnEnd { then() }
            start()
        }
    }

    private fun place() {
        val reach = radius * 1.7f
        setBounds((x - reach).roundToInt(), (y - reach).roundToInt(), (x + reach).roundToInt(), (y + reach).roundToInt())
        invalidateSelf()
    }

    override fun draw(canvas: Canvas) {
        val all = canvas.saveLayerAlpha(x - radius * 1.7f, y - radius * 1.7f, x + radius * 1.7f, y + radius * 1.7f, (strength * 255).roundToInt())
        canvas.translate(x, y)
        canvas.scale(size, size)
        canvas.translate(0f, 2 * density)
        canvas.drawCircle(0f, 0f, radius * 1.35f, shadow)
        canvas.translate(0f, -2 * density)
        canvas.drawCircle(0f, 0f, radius, shade)
        canvas.drawCircle(0f, 0f, radius, glass)
        canvas.drawCircle(0f, 0f, radius - rim.strokeWidth / 2, rim)
        canvas.restoreToCount(all)
    }

    private fun gradient(reach: Float, vararg stops: Pair<Float, Int>) = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = RadialGradient(0f, 0f, reach, stops.map { it.second }.toIntArray(), stops.map { it.first }.toFloatArray(), Shader.TileMode.CLAMP)
    }

    override fun setAlpha(alpha: Int) {}
    override fun setColorFilter(filter: ColorFilter?) {}
    @Deprecated("Deprecated in Java")
    override fun getOpacity() = PixelFormat.TRANSLUCENT
}
