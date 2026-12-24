package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.ActionButton
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol
import party.cleo.vendetta.reader.icon

@Composable
fun ActionRow(buttons: List<ActionButton>) {
    val perform = LocalPerform.current
    Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(10.dp)) {
        buttons.forEach { Pill(it.title, Modifier.weight(1f), symbol(it.icon), it.prominent, height = 44.dp) { perform(it.action) } }
    }
}
