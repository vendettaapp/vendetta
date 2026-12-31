package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.ActionButton
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.readable
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol

@Composable
fun ActionRow(buttons: List<ActionButton>, /** Where they stand on a wide screen. */ alignment: Alignment.Horizontal = Alignment.CenterHorizontally) {
    val perform = LocalActionHandler.current
    Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).wrapContentWidth(alignment).readable().fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
        buttons.forEach { Pill(it.title, Modifier.weight(1f), symbol(it.icon), it.prominent, height = 44.dp) { perform(it.action) } }
    }
}
