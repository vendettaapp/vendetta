package party.cleo.vendetta.reader

import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.usesTalkBack
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.semibold

/** For pages that move by themselves: there for a moment, and for as long as they are held. */
@Composable
fun AutomaticBar(model: ReaderModel, modifier: Modifier) {
    var isShown by remember { mutableStateOf(true) }
    val options = model.options
    LaunchedEffect(model.touches) {
        isShown = true
        delay(3000)
        isShown = false
    }
    AnimatedVisibility(isShown || model.isHeld || usesTalkBack, modifier.padding(bottom = 32.dp), fadeIn(), fadeOut()) {
        @Composable
        fun button(name: String, @DrawableRes icon: Int, onClick: () -> Unit) =
            Box(Modifier.size(44.dp).clip(CircleShape).clickable(onClick = onClick), Alignment.Center) { Symbol(icon, name, size = 22.dp, tint = Color.White) }
        Row(Modifier.clip(CircleShape).background(Glass).padding(horizontal = 6.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            button(T.reader.slower, R.drawable.ic_remove) { model.changeSpeed(-1) }
            Text(
                if (model.mode.isStrip()) "${(options.scrollSpeed / 80 * 100).roundToInt()}%" else "${options.pageSeconds.toInt()} s", Modifier.widthIn(min = 44.dp),
                style = Fonts.footnote.semibold.digits, color = Color.White, textAlign = TextAlign.Center,
            )
            button(T.reader.faster, R.drawable.ic_add) { model.changeSpeed(1) }
            button(if (model.isHeld) T.reader.goOn else T.reader.pause, if (model.isHeld) R.drawable.ic_play_arrow_fill else R.drawable.ic_pause_fill) { model.hold(!model.isHeld) }
            button(T.reader.stop, R.drawable.ic_close) { model.automate(false) }
        }
    }
}
