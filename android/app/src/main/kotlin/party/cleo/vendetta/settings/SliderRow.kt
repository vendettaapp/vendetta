package party.cleo.vendetta.settings

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.round
import androidx.compose.ui.unit.toSize
import kotlin.math.roundToInt
import party.cleo.vendetta.core.FormControl
import party.cleo.vendetta.core.FormRow
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.RowIcon
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueSlider
import party.cleo.vendetta.design.WithAfterName
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.materialSymbol
import party.cleo.vendetta.design.palette

/** The slider being moved in a sheet over the reader. All but this slider fades out meanwhile, so that the page shows what changes. */
// parity: reader.settings-fade
class SliderPreview {
    /** The last one that was moved, which stays until the sheet is back. */
    internal var row by mutableStateOf<Pair<FormRow, FormControl.Slider>?>(null)
    /** Behind its name. */
    internal var afterName by mutableStateOf<@Composable () -> Unit>({})
    /** In the window. */
    internal var frame by mutableStateOf(Rect.Zero)
    internal var isMoving by mutableStateOf(false)

    /** Of all but the slider. */
    @Composable
    fun opacity() = animateFloatAsState(if (isMoving) 0f else 1f, if (isEink) snap() else tween(200))
}

/** Null where no page is behind the settings. */
val LocalSliderPreview = staticCompositionLocalOf<SliderPreview?> { null }

@Composable
fun SliderRow(row: FormRow, control: FormControl.Slider, @DrawableRes icon: Int?, afterName: @Composable () -> Unit, change: (Double) -> Unit) {
    // Scrolling by a tap looks the same on the page.
    val preview = LocalSliderPreview.current.takeIf { row.id != "tapScroll" }
    val touches = remember { MutableInteractionSource() }
    val isMoving by touches.collectIsDraggedAsState()
    if (preview != null) {
        if (isMoving) SideEffect {
            preview.row = row to control
            preview.afterName = afterName
        }
        DisposableEffect(isMoving) {
            // By the time this ends, `isMoving` has the next value.
            val moved = isMoving
            if (moved) preview.isMoving = true
            onDispose { if (moved) preview.isMoving = false }
        }
    }
    val place = if (preview == null || !isMoving) Modifier else Modifier.onGloballyPositioned { preview.frame = Rect(it.positionInWindow(), it.size.toSize()) }
    SliderLine(row, control, icon, place, afterName, touches, change)
}

@Composable
private fun SliderLine(
    row: FormRow, control: FormControl.Slider, @DrawableRes icon: Int?, modifier: Modifier = Modifier, afterName: @Composable () -> Unit = {},
    touches: MutableInteractionSource = remember { MutableInteractionSource() }, change: (Double) -> Unit,
) = Column(modifier.padding(horizontal = 16.dp).padding(top = 12.dp)) {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        RowIcon(icon)
        LabelValueLayout(Modifier.weight(1f), label = { WithAfterName(afterName) { Text(row.label, it) } }) { Text(control.text, style = Fonts.body.digits, color = palette.muted) }
    }
    // The last step that was passed on, which the control only follows after it was saved.
    var changed by remember { mutableStateOf(control.value) }
    val isDragged by touches.collectIsDraggedAsState()
    LaunchedEffect(control.value, isDragged) { if (!isDragged) changed = control.value }
    ValueSlider(
        control.value.toFloat(), {
            // The core counts from the smallest value in steps.
            val value = control.min + ((it - control.min) / control.step).roundToInt() * control.step
            if (value == changed) return@ValueSlider
            changed = value
            change(value)
        }, Modifier.semantics {
            contentDescription = row.label
            stateDescription = control.text
        }, row.isEnabled, valueRange = control.min.toFloat()..control.max.toFloat(), touches = touches,
    )
}

/** Shows the slider being moved exactly where it is in the [content], which fades out. */
@Composable
fun FadingForSlider(preview: SliderPreview, opacity: () -> Float, content: @Composable () -> Unit) {
    var origin by remember { mutableStateOf(Offset.Zero) }
    Box(Modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInWindow() }) {
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = opacity() }) { content() }
        val (row, control) = preview.row ?: return@Box
        if (!preview.isMoving && opacity() == 1f || preview.frame.size == Size.Zero) return@Box
        Box(
            Modifier.offset { (preview.frame.topLeft - origin).round() }.width(with(LocalDensity.current) { preview.frame.width.toDp() })
                .clip(RoundedCornerShape(16.dp)).background(palette.group).clearAndSetSemantics {},
        ) { SliderLine(row, control, row.symbol?.let(::materialSymbol), afterName = preview.afterName) {} }
    }
}
