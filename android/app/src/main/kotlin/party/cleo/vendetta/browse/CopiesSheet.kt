package party.cleo.vendetta.browse

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.ActionHandler
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.components.component
import party.cleo.vendetta.components.rememberListStyle
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar

/** The sources that have a series, to open it at one of them. */
// parity: sources.copies
@Composable
fun CopiesSheet(copies: List<SeriesItem>, onClosed: () -> Unit, open: (SeriesItem) -> Unit) = Sheet(onClosed, isHalf = true) { close ->
    val app = app
    val context = LocalContext.current
    val perform = remember(copies) {
        ActionHandler(app, context) { place ->
            val item = copies.firstOrNull { it.id == (place as? Place.Series)?.id } ?: return@ActionHandler
            close()
            open(item)
        }
    }
    val style = rememberListStyle(false)
    SheetBar(T.everything.chooseASource, leading = { BarTextButton(T.common.cancel, onClick = close) })
    CompositionLocalProvider(LocalActionHandler provides perform) {
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) { component(results(copies), "copies", style, app) }
    }
}
