package party.cleo.vendetta.reader

import android.os.BatteryManager
import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.SliderDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.pageNumberText
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.StatusLineInfo
import party.cleo.vendetta.core.StatusLinePosition
import party.cleo.vendetta.core.StatusLineSize
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.OnPicture
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueSlider
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.available
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** The line with the page number, the time and the battery. */
// parity: reader.clock, reader.line
@Composable
fun BoxScope.StatusLine(model: ReaderModel, options: ReaderOptions) {
    val context = LocalContext.current
    val now by produceState(System.currentTimeMillis()) {
        while (true) {
            delay(60_000 - System.currentTimeMillis() % 60_000)
            value = System.currentTimeMillis()
        }
    }
    val battery = remember(now) { context.getSystemService(BatteryManager::class.java).getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) }
    val pages = if (model.isAtTransition || !model.current.isReady) 0 else model.current.pages.size
    val text = remember(now, options, model.page, model.lastPage, pages, model.current) {
        options.statusLine(StatusLineInfo(model.page.toUInt(), model.lastPage.toUInt(), pages.toUInt(), model.current.chapter.name, if (options.showsTimeLeft) model.secondsPerPage else null, Dates.time(now / 1000), battery.takeIf { it in 1..100 }?.toUInt()))
    }
    val (alignment, isInCorner) = when (options.statusLinePosition) {
        StatusLinePosition.BOTTOM -> Alignment.BottomCenter to false
        StatusLinePosition.BOTTOM_LEFT -> Alignment.BottomStart to true
        StatusLinePosition.BOTTOM_RIGHT -> Alignment.BottomEnd to true
        StatusLinePosition.TOP -> Alignment.TopCenter to false
        StatusLinePosition.TOP_LEFT -> Alignment.TopStart to true
        StatusLinePosition.TOP_RIGHT -> Alignment.TopEnd to true
    }
    val style = when (options.statusLineSize) {
        StatusLineSize.SMALL -> Fonts.caption2
        StatusLineSize.MEDIUM -> Fonts.footnote
        StatusLineSize.LARGE -> Fonts.subheadline
    }
    // The camera is never where the line usually is.
    val area = Modifier.align(alignment).then(if (options.statusLinePosition == StatusLinePosition.BOTTOM) Modifier else Modifier.displayCutoutPadding())
    // The corners of the screen are round, so there the line stays further away from the edge.
    if (text.isNotEmpty()) Text(
        text, area.padding(horizontal = Sizes.margin, vertical = if (isInCorner) 16.dp else 4.dp).background(if (isEink) Color.White else Color.Black.copy(alpha = 0.45f), CircleShape).padding(horizontal = 8.dp, vertical = 3.dp).clearAndSetSemantics {},
        style = style.semibold.digits, color = if (isEink) Color.Black else Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis,
    )
}

// parity: reader.progress-line
@Composable
fun ProgressLine(model: ReaderModel, modifier: Modifier) {
    val progress by animateFloatAsState((model.lastPage + 1f) / model.current.pages.size.coerceAtLeast(1))
    val isMirrored = model.mode == ReaderMode.RIGHT_TO_LEFT
    Canvas(modifier.fillMaxWidth().height(2.5.dp)) {
        drawRect(if (isEink) Color.White else Color.Black.copy(alpha = 0.4f))
        drawRect(if (isEink) Color.Black else Color.White, Offset(if (isMirrored) size.width * (1 - progress) else 0f, 0f), Size(size.width * progress, size.height))
    }
}

@Composable
fun Controls(model: ReaderModel, close: () -> Unit, open: (ReaderSheet) -> Unit) {
    CompositionLocalProvider(LocalContentColor provides OnPicture) {
        Column(Modifier.fillMaxSize()) {
            Row(
                Modifier.fillMaxWidth().shade(isAtTop = true).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
                    .padding(horizontal = Sizes.margin).padding(top = 8.dp, bottom = if (isEink) 8.dp else 32.dp),
                Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
            ) {
                RoundButton(T.common.close, R.drawable.ic_close, onClick = close)
                Box(Modifier.weight(1f), Alignment.Center) {
                    Column(
                        Modifier.clip(CircleShape).background(ControlBackground).edged(CircleShape).clickable(onClickLabel = T.android.showAllChapters) { open(ReaderSheet.CHAPTERS) }
                            .heightIn(min = 44.dp).padding(horizontal = Sizes.margin),
                        Arrangement.Center, Alignment.CenterHorizontally,
                    ) {
                        Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                            // parity: reader.private-sign
                            if (model.isPrivate) Symbol(R.drawable.ic_visibility_off, T.reader.privateReading, size = 14.dp)
                            Text(model.current.chapter.name, style = Fonts.subheadline.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Text(model.item.title, Modifier.faded(0.75f), style = Fonts.caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                ReaderMenu(model, open)
            }
            Box(Modifier.weight(1f))
            if (model.current.isReady) BottomControls(
                model, open,
                // Stays dark behind the page numbers of the thumbnails.
                Modifier.fillMaxWidth().shade(isAtTop = false, if (model.isScrubbing) 0.4f else 1f).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
                    .padding(top = if (isEink) 8.dp else 32.dp, bottom = 8.dp),
            )
        }
    }
}

// parity: reader.slider
@Composable
private fun BottomControls(model: ReaderModel, open: (ReaderSheet) -> Unit, modifier: Modifier) {
    /** The value of the slider while it is dragged. */
    var draggedValue by remember { mutableStateOf<Int?>(null) }
    val pages = model.current.pages.size
    // The slider has to reach its end when the last two pages are side by side.
    val shownPage = (draggedValue ?: model.lastPage).coerceIn(0, pages - 1)
    val firstPage = (draggedValue ?: model.page).coerceIn(0, shownPage)
    val next = model.next(model.current.chapter)
    val previous = model.previous(model.current.chapter)
    val isMirrored = model.mode == ReaderMode.RIGHT_TO_LEFT
    SelectionFeedback(draggedValue)
    Column(modifier, Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
        BackToPage(model)
        // Mirrors the bar for right to left.
        CompositionLocalProvider(LocalLayoutDirection provides if (isMirrored) LayoutDirection.Rtl else LayoutDirection.Ltr) {
            AnimatedVisibility(model.isScrubbing) { ThumbnailStrip(model, shownPage) }
            Row(Modifier.padding(horizontal = Sizes.margin), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundButton(T.reader.previousChapter, R.drawable.ic_skip_previous_fill, previous != null, isMirrored) { previous?.let(model::open) }
                // Without a background, the slider would be invisible on white pages.
                Column(Modifier.weight(1f).background(ControlBackground, RoundedCornerShape(22.dp)).padding(horizontal = 16.dp, vertical = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    ValueSlider(
                        shownPage.toFloat(), { value ->
                            val index = value.roundToInt()
                            if (index != shownPage) {
                                draggedValue = index
                                model.isScrubbing = true
                                model.scrubTo(index)
                            }
                        },
                        Modifier.semantics {
                            contentDescription = T.reader.page2
                            stateDescription = T.counts.of(number = shownPage + 1, total = pages)
                        },
                        enabled = pages > 1, valueRange = 0f..(pages - 1).coerceAtLeast(1).toFloat(), onValueChangeFinished = { draggedValue = null },
                        colors = SliderDefaults.colors(OnPicture, OnPicture, OnPicture, OnPicture.copy(alpha = 0.3f), OnPicture.copy(alpha = 0.3f)),
                    )
                    // In the same format as the status line.
                    Text(pageNumberText(firstPage.toUInt(), shownPage.toUInt(), pages.toUInt()), Modifier.clearAndSetSemantics {}, style = Fonts.caption.semibold.digits.copy(textDirection = TextDirection.Ltr))
                }
                RoundButton(T.reader.nextChapter, R.drawable.ic_skip_next_fill, next != null, isMirrored) { next?.let(model::open) }
            }
        }
        ReaderButtons(model, open)
    }
}

/** The button that returns to the position before a jump. */
@Composable
private fun BackToPage(model: ReaderModel) {
    val position = model.returnPosition ?: return
    if (model.isAtReturnPosition) return
    val isSameChapter = position.chapter.id == model.current.id
    Row(
        Modifier.clip(CircleShape).background(ControlBackground).edged(CircleShape).clickable(onClick = model::goBack).heightIn(min = Sizes.chip).padding(horizontal = 14.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
    ) {
        Symbol(R.drawable.ic_undo, size = 16.dp)
        Text(if (isSameChapter) T.reader.backToPage(position.page.toInt() + 1) else T.reader.backTo(position.chapter.name), style = Fonts.footnote.semibold.digits, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

val ControlBackground get() = if (isEink) Color.White else Color(0xff2c2c2e).copy(alpha = 0.85f)

/** Behind the controls at an edge, so that they can be read on any page. */
private fun Modifier.shade(isAtTop: Boolean, darkAt: Float = 1f): Modifier {
    val dark = Color.Black.copy(alpha = 0.75f)
    return if (!isEink) background(if (isAtTop) Brush.verticalGradient(listOf(dark, Color.Transparent)) else Brush.verticalGradient(0f to Color.Transparent, darkAt to dark))
    else background(Color.White).drawBehind { drawRect(Color.Black, Offset(0f, if (isAtTop) size.height - 2.dp.toPx() else 0f), Size(size.width, 2.dp.toPx())) }
}

@Composable
fun RoundButton(name: String, @DrawableRes icon: Int, enabled: Boolean = true, isMirrored: Boolean = false, isOn: Boolean? = null, onClick: () -> Unit) = Box(
    (if (isEink) Modifier.available(enabled, 0f, isSymbol = true) else Modifier).size(44.dp).clip(CircleShape).background(if (isOn == true && isEink) OnPicture else ControlBackground).edged(CircleShape).clickable(enabled, onClick = onClick).available(enabled, 0.4f).semantics { if (isOn != null) selected = isOn }, Alignment.Center,
) { Symbol(icon, name, Modifier.graphicsLayer { scaleX = if (isMirrored) -1f else 1f }, 22.dp, if (isOn == true) (if (isEink) ControlBackground else Color.Yellow) else palette.text) }
