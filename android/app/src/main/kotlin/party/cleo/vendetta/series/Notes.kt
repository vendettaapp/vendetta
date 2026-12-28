package party.cleo.vendetta.series

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.components.text
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.settings.color

/** The user's private notes about a series. */
// parity: series.note
@Composable
fun NoteBox(note: String, modifier: Modifier = Modifier, edit: () -> Unit) = Row(
    modifier.fillMaxWidth().padding(horizontal = Sizes.margin).panel(palette).clickable(onClickLabel = T.android.editTheNote, onClick = edit).padding(palette.inset(14.dp)),
    Arrangement.spacedBy(10.dp),
) {
    Symbol(R.drawable.ic_sticky_note_2, size = 18.dp, tint = palette.muted)
    Text(note, Modifier.weight(1f), style = Fonts.subheadline, maxLines = 6, overflow = TextOverflow.Ellipsis)
}

@Composable
fun NoteEditor(note: String, save: (String) -> Unit, onClosed: () -> Unit) {
    var text by remember { mutableStateOf(TextFieldValue(note, TextRange(note.length))) }
    val focus = remember { FocusRequester() }
    val isChanged = text.text != note
    // What was written isn't lost to a careless swipe.
    Sheet(onClosed, preventsDismissal = isChanged) { close ->
        val finish = { new: String ->
            save(new.trim())
            close()
        }
        SheetBar(T.notes.note, { BarTextButton(T.common.cancel, onClick = close) }, { BarTextButton(T.common.done, isChanged) { finish(text.text) } })
        LazyColumn(Modifier.imePadding(), contentPadding = PaddingValues(bottom = 24.dp)) {
            group(footer = T.notes.onlyForYouItStays) {
                row {
                    NoteField(text, T.notes.note, Modifier.focusRequester(focus), minLines = 6) { text = it }
                    LaunchedEffect(Unit) { focus.requestFocus() }
                }
            }
            if (note.isNotEmpty()) group { row { ButtonRow(T.notes.deleteNote, destructive = true) { finish("") } } }
        }
    }
}

@Composable
fun NoteField(text: TextFieldValue, label: String, modifier: Modifier = Modifier, minLines: Int = 3, change: (TextFieldValue) -> Unit) = Box {
    BasicTextField(
        text, change, modifier.fillMaxWidth().padding(16.dp).semantics { contentDescription = label },
        textStyle = Fonts.body.copy(color = palette.text), cursorBrush = SolidColor(palette.link), minLines = minLines,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences),
    )
    if (text.text.isEmpty()) Text(label, Modifier.padding(16.dp).clearAndSetSemantics {}, color = palette.muted)
}
