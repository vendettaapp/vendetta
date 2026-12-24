package party.cleo.vendetta.reader

import android.os.BatteryManager
import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Slider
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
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
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** The page, the time and the battery. */
// parity: reader.clock
@Composable
fun Status(model: ReaderModel, options: ReaderOptions, modifier: Modifier) {
    val context = LocalContext.current
    val now by produceState(System.currentTimeMillis()) {
        while (true) {
            delay(60_000 - System.currentTimeMillis() % 60_000)
            value = System.currentTimeMillis()
        }
    }
    val page = "${model.page + 1} / ${model.current.pages.size}".takeIf { options.showsPageNumber && !model.isAtTurn && model.current.isReady }
    val clock = remember(now, options.showsClock) {
        if (!options.showsClock) return@remember emptyList()
        val battery = context.getSystemService(BatteryManager::class.java).getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
        listOfNotNull(Dates.time(now / 1000), "$battery%".takeIf { battery in 1..100 })
    }
    val text = (listOfNotNull(page) + clock).joinToString("  ·  ")
    if (text.isNotEmpty()) Text(
        text, modifier.padding(bottom = 4.dp).background(Color.Black.copy(alpha = 0.45f), CircleShape).padding(horizontal = 8.dp, vertical = 3.dp).clearAndSetSemantics {},
        style = Fonts.caption2.semibold.digits, color = Color.White,
    )
}

@Composable
fun Controls(model: ReaderModel, close: () -> Unit, open: (ReaderSheet) -> Unit) {
    val shade = Color.Black.copy(alpha = 0.75f)
    CompositionLocalProvider(LocalContentColor provides Color.White) {
        Column(Modifier.fillMaxSize()) {
            Row(
                Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(shade, Color.Transparent))).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
                    .padding(horizontal = Sizes.margin).padding(top = 8.dp, bottom = 32.dp),
                Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
            ) {
                Round(T.common.close, R.drawable.ic_close, onClick = close)
                Box(Modifier.weight(1f), Alignment.Center) {
                    Column(
                        Modifier.clip(CircleShape).background(Glass).clickable(onClickLabel = T.android.showAllChapters) { open(ReaderSheet.CHAPTERS) }
                            .heightIn(min = 44.dp).padding(horizontal = Sizes.margin),
                        Arrangement.Center, Alignment.CenterHorizontally,
                    ) {
                        Text(model.current.chapter.name, style = Fonts.subheadline.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(model.item.title, Modifier.alpha(0.75f), style = Fonts.caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                ReaderMenu(model, open)
            }
            Box(Modifier.weight(1f))
            if (model.current.isReady) Bottom(
                model, open,
                Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, shade))).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
                    .padding(top = 32.dp, bottom = 8.dp),
            )
        }
    }
}

// parity: reader.slider
@Composable
private fun Bottom(model: ReaderModel, open: (ReaderSheet) -> Unit, modifier: Modifier) {
    /** The slider's own value while a finger is on it. */
    var sliding by remember { mutableStateOf<Int?>(null) }
    val pages = model.current.pages.size
    val shown = (sliding ?: model.page).coerceIn(0, pages - 1)
    val next = model.next(model.current.chapter)
    val previous = model.previous(model.current.chapter)
    val isMirrored = model.mode == ReaderMode.RIGHT_TO_LEFT
    SelectionFeedback(sliding)
    Column(modifier, Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
        BackToPage(model)
        // Forward is to the left, so the whole bar is.
        CompositionLocalProvider(LocalLayoutDirection provides if (isMirrored) LayoutDirection.Rtl else LayoutDirection.Ltr) {
            AnimatedVisibility(model.isScrubbing) { PageStrip(model, shown) }
            Row(Modifier.padding(horizontal = Sizes.margin), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                Round(T.reader.previousChapter, R.drawable.ic_skip_previous_fill, previous != null, isMirrored) { previous?.let(model::open) }
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                    Slider(
                        shown.toFloat(), { value ->
                            val index = value.roundToInt()
                            if (index != shown) {
                                sliding = index
                                model.isScrubbing = true
                                model.skim(index)
                            }
                        },
                        Modifier.semantics {
                            contentDescription = T.reader.page2
                            stateDescription = T.counts.of(number = shown + 1, total = pages)
                        },
                        enabled = pages > 1, valueRange = 0f..(pages - 1).coerceAtLeast(1).toFloat(), onValueChangeFinished = { sliding = null },
                        colors = SliderDefaults.colors(Color.White, Color.White, Color.White, Color.White.copy(alpha = 0.3f), Color.White.copy(alpha = 0.3f)),
                    )
                    Text(T.counts.of(number = shown + 1, total = pages), style = Fonts.caption.semibold.digits.copy(textDirection = TextDirection.Ltr))
                }
                Round(T.reader.nextChapter, R.drawable.ic_skip_next_fill, next != null, isMirrored) { next?.let(model::open) }
            }
        }
        ReaderButtons(model, open)
    }
}

/** The way back after a jump. */
@Composable
private fun BackToPage(model: ReaderModel) {
    val origin = model.origin ?: return
    if (model.isAtOrigin) return
    val isHere = origin.chapter.id == model.current.id
    Row(
        Modifier.clip(CircleShape).background(Glass).clickable(onClick = model::goBack).heightIn(min = Sizes.chip).padding(horizontal = 14.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
    ) {
        Symbol(R.drawable.ic_undo, size = 16.dp)
        Text(if (isHere) T.reader.backToPage(origin.page + 1) else T.reader.backTo(origin.chapter.name), style = Fonts.footnote.semibold.digits, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

val Glass = Color(0xff2c2c2e).copy(alpha = 0.85f)

@Composable
fun Round(name: String, @DrawableRes icon: Int, enabled: Boolean = true, isMirrored: Boolean = false, isOn: Boolean? = null, onClick: () -> Unit) = Box(
    Modifier.size(44.dp).clip(CircleShape).background(Glass).clickable(enabled, onClick = onClick).alpha(if (enabled) 1f else 0.4f).semantics { if (isOn != null) selected = isOn }, Alignment.Center,
) { Symbol(icon, name, Modifier.graphicsLayer { scaleX = if (isMirrored) -1f else 1f }, 22.dp, if (isOn == true) Color.Yellow else palette.text) }
