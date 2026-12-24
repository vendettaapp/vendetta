package party.cleo.vendetta.reader

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.T
import party.cleo.vendetta.components.rememberChoice
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.settings.FormKind
import party.cleo.vendetta.settings.form
import party.cleo.vendetta.settings.rememberForm

/** Every change shows right away behind it. */
// parity: reader.series-settings
@Composable
fun SettingsForReader(model: ReaderModel, onClosed: () -> Unit) = Sheet(onClosed, isHalf = true) { close ->
    var isForSeries by rememberChoice("reader settings of series")
    val form = rememberForm(if (isForSeries) FormKind.Reader(model.item.id, model.usual) else FormKind.Reader(null, model.mode))
    SheetBar(T.reader.reader, trailing = { BarButton(T.common.done, onClick = close) })
    Segments(listOf(false to T.reader.allSeries, true to T.reader.thisSeries), isForSeries, Modifier.padding(horizontal = Sizes.margin)) { isForSeries = it }
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) { form(form) }
    ErrorDialog(form.error) { form.error = null }
}
