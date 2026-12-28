package party.cleo.vendetta.library

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DatePickerState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.time.LocalDate
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.TouchIndicators
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.components.text
import party.cleo.vendetta.core.Priority
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.TrackingDetails
import party.cleo.vendetta.core.TrackingField
import party.cleo.vendetta.core.TrackingOptions
import party.cleo.vendetta.core.chapterOffsetText
import party.cleo.vendetta.core.stepChapter
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.available
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.scaledWithText
import party.cleo.vendetta.series.NoteField

/** Everything that the tracker keeps about a series: what changes often first, the rest below. */
// parity: series.tracking-details
@Composable
fun TrackingEditor(tracker: String, item: SeriesItem, options: TrackingOptions, original: Tracking, save: (Tracking?) -> Unit, onClosed: () -> Unit) {
    val app = app
    val core = app.core
    var edited by remember { mutableStateOf(original) }
    var chapter by remember { mutableStateOf(original.chapter.orEmpty()) }
    var volume by remember { mutableStateOf(original.volume.orEmpty()) }
    var rereads by remember { mutableStateOf(original.rereads?.toString().orEmpty()) }
    var note by remember { mutableStateOf(TextFieldValue(original.note.orEmpty())) }
    var isRemoving by remember { mutableStateOf(false) }
    var isListing by remember { mutableStateOf(false) }
    // What its own tracker has a place for. A list across trackers has series of many.
    var sheet by remember { mutableStateOf(core.logErrors { trackingDetails(tracker, item.id) }) }
    var firstChapter by remember { mutableStateOf(sheet?.firstChapter?.takeIf { it > 0u }?.toString().orEmpty()) }
    var ahead by remember { mutableStateOf(sheet?.chapterOffset?.takeIf { it != 0 }?.toString().orEmpty()) }
    LaunchedEffect(Unit) {
        // The ones that are known do when the tracker doesn't answer.
        if (TrackingField.LISTS in sheet?.options?.keeps.orEmpty()) failure { sheet = sheet?.copy(lists = app.runInBackground { fetchTrackerLists(tracker, item.id) }) }
    }
    // Keyboards in many regions type a comma.
    fun label(text: String) = text.trim().replace(',', '.').ifEmpty { null }
    fun added() = ahead.trim().toIntOrNull() ?: 0
    val isNoted = note.text != original.note.orEmpty()
    fun result() = edited.copy(
        chapter = label(chapter), volume = label(volume).takeIf { label(chapter) != null }, rereads = rereads.trim().toUIntOrNull()?.takeIf { it > 0u },
        // One that wasn't touched stays as it is, with the empty lines that it may have.
        note = if (isNoted) note.text.trim().ifEmpty { null } else original.note,
    )
    Sheet(onClosed, preventsDismissal = isNoted) { close ->
        val finish = { new: Tracking? ->
            val known = sheet
            val first = firstChapter.trim().toUIntOrNull() ?: 0u
            val by = added()
            if (new != null && known != null && (first != known.firstChapter || by != (known.chapterOffset ?: 0))) {
                core.showErrors { setChapterOffset(tracker, item.id, first, by) }
                app.linksChanged()
                // What counts as read and as new goes by it.
                app.librariesChanged()
            }
            if (new != original) save(new)
            close()
        }
        SheetBar(item.title, { BarTextButton(T.common.cancel, onClick = close) }, { BarTextButton(T.common.save) { finish(result()) } })
        LazyColumn(Modifier.imePadding(), contentPadding = PaddingValues(bottom = 24.dp)) {
            group {
                row { ChoiceRow(T.library.status, edited.status, options.statuses.map { it to Texts.observed(it.label()) }) {
                    // The chapter that goes along with it is there to see before it is saved.
                    val new = result().withStatus(it, item)
                    edited = edited.copy(status = it)
                    chapter = new.chapter.orEmpty()
                    volume = new.volume.orEmpty()
                } }
                row {
                    Column {
                        NumberRow(T.library.lastChapterRead, chapter, item.chapter) { chapter = it }
                        ChapterStepper(label(chapter), item.chapter) { chapter = it }
                    }
                }
                if (options.volumes) row { NumberRow(T.library.volume, volume, null) { volume = it } }
                options.score?.let { scale ->
                    row { ChoiceRow(T.library.score, edited.score, listOf<Pair<Double?, String>>(null to T.library.noScore) + scale.options(original.score).map { it to score(it) }) { edited = edited.copy(score = it) } }
                }
            }
            val keeps = sheet?.options?.keeps.orEmpty()
            if (keeps.any { it == TrackingField.STARTED_AT || it == TrackingField.FINISHED_AT || it == TrackingField.REREADS }) group {
                if (TrackingField.STARTED_AT in keeps) row { DateRow(T.library.started, edited.startedAt) { edited = edited.copy(startedAt = it) } }
                if (TrackingField.FINISHED_AT in keeps) row { DateRow(T.library.finished, edited.finishedAt) { edited = edited.copy(finishedAt = it) } }
                if (TrackingField.REREADS in keeps) row { NumberRow(T.library.timesReread, rereads, null, KeyboardType.Number) { rereads = it } }
            }
            val known = sheet
            if (known != null && keeps.any { it == TrackingField.LISTS || it == TrackingField.PRIORITY || it == TrackingField.PRIVATE || it == TrackingField.NOTE }) {
                group(footer = if (TrackingField.NOTE in keeps && known.options.openNotes) T.library.notesAreOpen(known.trackerName) else null) {
                    if (TrackingField.LISTS in keeps) row { LinkRow(T.library.lists, detail = edited.lists.joinToString(", ").ifEmpty { T.library.none }) { isListing = true } }
                    if (TrackingField.PRIORITY in keeps) row {
                        // Trackers that have one don't let go of it.
                        val none = listOf<Pair<Priority?, String>>(null to T.library.none).takeIf { original.priority == null }.orEmpty()
                        ChoiceRow(T.library.priority, edited.priority, none + listOf(Priority.HIGH, Priority.MEDIUM, Priority.LOW).map { it to Texts.observed(it.label()) }) { edited = edited.copy(priority = it) }
                    }
                    if (TrackingField.PRIVATE in keeps) row { SwitchRow(T.library.private, edited.isPrivate) { edited = edited.copy(isPrivate = it) } }
                    if (TrackingField.NOTE in keeps) row { NoteField(note, T.library.noteOn(known.trackerName)) { note = it } }
                }
            }
            // parity: series.counting
            if (known != null) group(footer = Texts.joinSentences(T.library.earlierChaptersDontCount, known.chapterOffset?.let { chapterOffsetText(added()) })) {
                row { NumberRow(T.library.startedAtChapter, firstChapter, null, KeyboardType.Number) { firstChapter = it } }
                if (known.chapterOffset != null) row { NumberRow(T.library.addToNumbers, ahead, null, KeyboardType.Text) { ahead = it } }
            }
            group { row { ButtonRow(T.library.removeFromLibrary, destructive = true) { isRemoving = true } } }
        }
        if (isRemoving) {
            ConfirmRemoval(T.library.removeQuestion(item.title), T.library.thisAlsoDeletesYourProgress, tracker, listOf(item.id), { isRemoving = false }) { finish(null) }
        }
        sheet?.takeIf { isListing }?.let { TrackerListsSheet(it, edited.lists, { lists -> edited = edited.copy(lists = lists) }) { isListing = false } }
    }
}

@Composable
private fun NumberRow(label: String, text: String, hint: String?, keyboard: KeyboardType = KeyboardType.Decimal, change: (String) -> Unit) = FormRowLayout {
    LabelValueLayout(Modifier.weight(1f), label = { Text(label) }) {
        Field(
            text, change, hint?.let { T.library.ofTotal(it) } ?: T.library.none, Modifier.width(112.dp.scaledWithText).semantics { contentDescription = label },
            keyboard = KeyboardOptions(keyboardType = keyboard), style = Fonts.body.digits.copy(textAlign = TextAlign.End), height = 36.dp,
        )
    }
}

/** Nothing counts before it is saved. */
// parity: library.steps
@Composable
private fun ChapterStepper(chapter: String?, newest: String?, change: (String) -> Unit) = FlowRow(Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(bottom = 10.dp), Arrangement.SpaceBetween, Arrangement.spacedBy(10.dp)) {
    @Composable
    fun step(icon: Int, name: String, by: Int, enabled: Boolean) = Box(
        Modifier.available(enabled, 0.4f, isSymbol = true).size(58.dp, 40.dp).clip(palette.control).background(palette.fill).edged(palette.control).clickable(enabled, role = Role.Button) { change(stepChapter(chapter.orEmpty(), by)) }, Alignment.Center,
    ) { Symbol(icon, name, size = 20.dp) }
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        step(R.drawable.ic_remove, T.library.oneLess, -1, chapter != null)
        step(R.drawable.ic_add, T.library.oneMore, 1, true)
    }
    if (newest != null) Pill(T.library.newest(newest), enabled = chapter != newest) { change(newest) }
}

/** A date that can be missing, or lack its day. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DateRow(label: String, date: String?, change: (String?) -> Unit) {
    var isPicking by remember { mutableStateOf(false) }
    LinkRow(label, detail = date?.let(Dates::partial) ?: T.library.none) { isPicking = true }
    if (!isPicking) return
    val today = remember { LocalDate.now() }
    val day = 86_400_000L
    val state = remember {
        DatePickerState(Texts.locale, (date?.let(Dates::parseDay) ?: today).toEpochDay() * day, selectableDates = object : SelectableDates {
            override fun isSelectableDate(utcTimeMillis: Long) = utcTimeMillis <= today.toEpochDay() * day
            override fun isSelectableYear(year: Int) = year <= today.year
        })
    }
    val finish = { new: String? ->
        change(new)
        isPicking = false
    }
    DatePickerDialog(
        { isPicking = false }, { TextButton({ finish(state.selectedDateMillis?.let { LocalDate.ofEpochDay(it / day).toString() }) }) { Text(T.common.ok) } },
        dismissButton = {
            if (date != null) TextButton({ finish(null) }) { Text(T.library.removeDate, color = palette.destructive) }
            TextButton({ isPicking = false }) { Text(T.common.cancel) }
        },
        colors = DatePickerDefaults.colors(containerColor = palette.sheet),
    ) {
        TouchIndicators.ShowInDialog()
        DatePicker(state, title = { Text(label, Modifier.padding(start = 24.dp, top = 16.dp), style = Fonts.subheadline, color = palette.muted) }, showModeToggle = false, colors = DatePickerDefaults.colors(containerColor = palette.sheet))
    }
}

/** The user's own lists on the tracker. */
@Composable
private fun TrackerListsSheet(sheet: TrackingDetails, picked: List<String>, pick: (List<String>) -> Unit, onClosed: () -> Unit) {
    var isNaming by remember { mutableStateOf(false) }
    fun toggle(list: String) = pick(if (list in picked) picked - list else if (sheet.options.oneList) listOf(list) else picked + list)
    Sheet(onClosed) { close ->
        SheetBar(T.library.lists, trailing = { BarTextButton(T.common.done, onClick = close) })
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            group(footer = T.library.listsText(sheet.trackerName)) {
                (sheet.lists + (picked - sheet.lists.toSet())).forEach { list ->
                    row {
                        val isIn = list in picked
                        FormRowLayout(Modifier.semantics { selected = isIn }, onClick = { toggle(list) }) {
                            Text(list, Modifier.weight(1f))
                            Symbol(if (isIn) R.drawable.ic_check_circle_fill else R.drawable.ic_circle, tint = if (isIn) palette.primary else palette.muted.faded(0.5f))
                        }
                    }
                }
                row { ButtonRow(T.library.newList, R.drawable.ic_add) { isNaming = true } }
            }
        }
        if (isNaming) TextPromptDialog(T.library.newList, button = T.common.save, placeholder = T.categories.name, onClosed = { isNaming = false }) { name ->
            if (name.trim() !in picked) toggle(name.trim())
        }
    }
}
