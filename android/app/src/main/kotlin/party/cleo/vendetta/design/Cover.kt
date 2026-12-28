package party.cleo.vendetta.design

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Every cover in the app, so that they all have one shape. Without a width it fills the column of a grid. */
@Composable
fun Cover(url: String?, width: Dp? = null, modifier: Modifier = Modifier, /** Inside a box that is cut to shape itself. */ isUnclipped: Boolean = false, /** The same one from where the user came from. */ placeholder: String? = null, /** Only for lists: on its own page, a series shows its cover as it is. */ isMature: Boolean = false, marks: @Composable BoxScope.() -> Unit = {}) {
    Box(
        modifier.then(if (width == null) Modifier.fillMaxWidth() else Modifier.width(width)).aspectRatio(palette.coverAspect)
            .then(if (isUnclipped) Modifier else RoundedCornerShape(palette.cornerRadius).let { Modifier.clip(it).border(0.5.dp, if (isEink) palette.border else palette.text.copy(alpha = 0.08f), it) }),
    ) {
        RemoteImage(url, Modifier.fillMaxSize(), meanwhile = placeholder, isMature = isMature)
        marks()
    }
}
