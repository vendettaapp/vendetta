package party.cleo.vendetta.library

import party.cleo.vendetta.app.Texts
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.T
import party.cleo.vendetta.components.text
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.TrackingOptions
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group

@Composable
fun TrackingEditor(item: SeriesItem, options: TrackingOptions, original: Tracking, save: (Tracking?) -> Unit, onClosed: () -> Unit) {
    var status by remember { mutableStateOf(original.status) }
    var chapter by remember { mutableStateOf(original.chapter.orEmpty()) }
    var volume by remember { mutableStateOf(original.volume.orEmpty()) }
    var value by remember { mutableStateOf(original.score) }
    var isRemoving by remember { mutableStateOf(false) }
    // Keyboards in many regions type a comma.
    fun label(text: String) = text.trim().replace(',', '.').ifEmpty { null }
    Sheet(onClosed) { close ->
        val finish = { new: Tracking? ->
            if (new != original) save(new)
            close()
        }
        SheetBar(
            item.title, { BarButton(T.common.cancel, onClick = close) },
            { BarButton(T.common.save) { finish(Tracking(status, label(chapter), label(volume).takeIf { label(chapter) != null }, value)) } },
        )
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            group {
                row { ChoiceRow(T.library.status, status, options.statuses.map { it to Texts.said(it.label()) }) { status = it } }
                row { NumberRow(T.library.lastChapterRead, chapter, item.chapter) { chapter = it } }
                if (options.volumes) row { NumberRow(T.library.volume, volume, null) { volume = it } }
                options.score?.let { scale ->
                    row { ChoiceRow(T.library.score, value, listOf<Pair<Double?, String>>(null to T.library.noScore) + scale.options(original.score).map { it to score(it) }) { value = it } }
                }
            }
            group { row { ButtonRow(T.library.removeFromLibrary, destructive = true) { isRemoving = true } } }
        }
        if (isRemoving) {
            Confirm(
                T.library.removeQuestion(item.title), T.library.thisAlsoDeletesYourProgress, T.common.remove, onClosed = { isRemoving = false },
            ) { finish(null) }
        }
    }
}

@Composable
private fun NumberRow(label: String, text: String, hint: String?, change: (String) -> Unit) = FormLine {
    Text(label, Modifier.weight(1f))
    Field(
        text, change, hint?.let { T.library.ofTotal(it) } ?: T.library.none, Modifier.weight(0.6f).semantics { contentDescription = label },
        keyboard = KeyboardOptions(keyboardType = KeyboardType.Decimal), style = Fonts.body.digits.copy(textAlign = TextAlign.End), height = 36.dp,
    )
}
