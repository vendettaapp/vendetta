package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T

/** The bar at the bottom while several things are picked. */
@Composable
fun BottomBar(content: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth().background(palette.card).navigationBarsPadding().padding(horizontal = Sizes.margin, vertical = 6.dp), content = content)

@Composable
fun BottomBarButton(text: String, icon: Int, enabled: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val color = if (enabled) palette.text else palette.muted.faded(0.6f)
    Column(
        modifier.fillMaxWidth().clickable(enabled, role = Role.Button, onClick = onClick).heightIn(min = 52.dp).padding(vertical = 5.dp),
        Arrangement.spacedBy(3.dp), Alignment.CenterHorizontally,
    ) {
        Symbol(icon, tint = color)
        // Some languages need two lines.
        LimitTextScale { Text(text, style = Fonts.caption2, color = color, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis) }
    }
}

/** The mark on a series while several are being picked. */
@Composable
fun BoxScope.SelectionMark(isOn: Boolean) {
    val modifier = Modifier.align(Alignment.TopStart).padding(5.dp).size(26.dp).clip(CircleShape)
    if (isOn) Symbol(R.drawable.ic_check_circle_fill, T.android.selected, modifier.background(palette.onPrimary), 26.dp, palette.primary)
    else Symbol(R.drawable.ic_circle, T.android.notSelected, modifier.background(Color.Black.faded(0.35f)), 26.dp, Color.White)
}
