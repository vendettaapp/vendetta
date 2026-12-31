package party.cleo.vendetta.browse

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.FilterOption
import party.cleo.vendetta.core.FilterOptionState
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.SavedLibraryFilter
import party.cleo.vendetta.core.filterOptionState
import party.cleo.vendetta.core.filterSummary
import party.cleo.vendetta.core.toggleFilterOption
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.scaledWithText

private fun number(value: Double) = value.toBigDecimal().stripTrailingZeros().toPlainString()

/** Edits a copy; results change when the sheet is applied. */
// parity: search.filters
@Composable
fun FilterSheet(
    available: List<Filter>, filters: Filters, apply: (Filters) -> Unit,
    /** The filter that decides which other filters there are. */
    leading: String? = null, load: suspend (Filters) -> Unit = {},
    /** The shelf that the filters are saved in. [filters] are others that the user tries on it, or none. */
    shelf: SavedLibraryFilter? = null,
    /** Saves the filters as a new shelf of the library, or without a name in [shelf]. Returns whether that worked, as another shelf may have the name. */
    saveFilter: ((Filters, String?) -> Boolean)? = null,
    /** How many series match the filters, if that is known without a request. */
    count: (suspend (Filters) -> Int?)? = null,
    onClosed: () -> Unit,
) {
    // What "Reset" goes back to.
    val start = shelf?.filters.orEmpty()
    var draft by remember { mutableStateOf(filters.ifEmpty { start }) }
    val isChanged = draft != start
    var previousLeadingValue by remember { mutableStateOf(leading?.let { filters[it] }) }
    val currentLeadingValue = leading?.let { draft[it] }
    LaunchedEffect(currentLeadingValue) {
        if (currentLeadingValue == previousLeadingValue) return@LaunchedEffect
        previousLeadingValue = currentLeadingValue
        draft = draft.filterKeys { it == leading }
        load(draft)
    }
    // parity: sources.late-filters
    LaunchedEffect(currentLeadingValue) {
        // Some sources only know all of their filters once their site has answered.
        if (currentLeadingValue == null) return@LaunchedEffect
        listOf(2.seconds, 4.seconds).forEach {
            delay(it)
            load(draft)
        }
    }
    var openFilter by remember { mutableStateOf<Filter.MultiSelect?>(null) }
    var isNaming by remember { mutableStateOf(false) }
    val matchingCount by produceState<Int?>(null, draft) { value = count?.invoke(draft) }
    Sheet(onClosed) { close ->
        val list = openFilter
        if (list != null) {
            BackHandler { openFilter = null }
            OptionList(list, draft[list.id], { draft = draft.updated(list.id, it) }) { openFilter = null }
        } else {
            SheetBar(
                T.filters.filters,
                { BarTextButton(T.common.reset, isChanged) { draft = start } },
                { BarTextButton(matchingCount?.let { T.filters.showCount(it) } ?: T.filters.apply) { apply(if (shelf != null && !isChanged) emptyMap() else draft); close() } },
            )
            LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
                group {
                    available.forEach { filter ->
                        row { FilterRow(filter, draft[filter.id], { draft = draft.updated(filter.id, it) }) { openFilter = it } }
                    }
                }
                // parity: library.own-shelves
                if (saveFilter != null) group(footer = if (shelf == null) T.filters.itStandsNextToYour else T.filters.shelfKeepsFilters) {
                    if (shelf != null) row {
                        ButtonRow(T.filters.saveToShelf(shelf.name), enabled = isChanged && draft.isNotEmpty()) {
                            if (saveFilter(draft, null)) close()
                        }
                    }
                    row { ButtonRow(T.filters.saveAsShelf, enabled = draft.isNotEmpty()) { isNaming = true } }
                }
            }
            if (isNaming && saveFilter != null) TextPromptDialog(T.filters.newShelf, button = T.common.save, placeholder = T.theme.name, onClosed = { isNaming = false }) {
                if (saveFilter(draft, it.trim())) close()
            }
        }
    }
}

@Composable
private fun FilterRow(filter: Filter, value: FilterValue?, change: (FilterValue?) -> Unit, open: (Filter.MultiSelect) -> Unit) = when (filter) {
    is Filter.Note -> FormRowLayout { Text(filter.text, style = Fonts.footnote, color = palette.muted) }
    is Filter.Text -> FormRowLayout {
        Field((value as? FilterValue.Text)?.value.orEmpty(), { change(if (it.isEmpty()) null else FilterValue.Text(it)) }, filter.title, clears = true)
    }
    is Filter.Toggle -> SwitchRow(filter.title, value == FilterValue.Toggle(true)) { change(if (it) FilterValue.Toggle(true) else null) }
    is Filter.Select -> ChoiceRow(
        filter.title, (value as? FilterValue.Select)?.value ?: filter.options.firstOrNull()?.id, filter.options.map { it.id to it.title },
    ) { change(nextState(filter, it)) }
    is Filter.Range -> RangeRow(filter.title, filter.min, filter.max, value as? FilterValue.Range, change)
    is Filter.MultiSelect ->
        if (filter.options.size > 12) LinkRow(filter.title, detail = filterSummary(value)) { open(filter) }
        else OptionChips(filter, value, change)
}

/** Options to include, or to exclude with a second tap. */
@Composable
fun OptionChips(filter: Filter.MultiSelect, value: FilterValue?, change: (FilterValue?) -> Unit) = Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), Arrangement.spacedBy(10.dp)) {
    Text(filter.title)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(Sizes.chipGap), verticalArrangement = Arrangement.spacedBy(Sizes.chipGap)) {
        filter.options.forEach { option ->
            val mark = filterOptionState(value, option.id)
            ChipBox(mark != FilterOptionState.OFF, if (mark == FilterOptionState.EXCLUDE) palette.destructive else null, onClick = { change(toggleFilterOption(value, option.id, filter.canExclude)) }) {
                Text(option.title, Modifier.semantics { stateDescription = mark.label }, textDecoration = if (mark == FilterOptionState.EXCLUDE) TextDecoration.LineThrough else null, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

private val FilterOptionState.label
    get() = when (this) {
        FilterOptionState.OFF -> ""
        FilterOptionState.INCLUDE -> T.filters.included2
        FilterOptionState.EXCLUDE -> T.filters.excluded2
    }

@Composable
private fun RangeRow(title: String, minimum: Double, maximum: Double, value: FilterValue.Range?, change: (FilterValue?) -> Unit) {
    fun set(min: Double?, max: Double?) = change(if (min == null && max == null) null else FilterValue.Range(min, max))
    FormRowLayout {
        // Large text puts the numbers below the name.
        FlowRow(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            Text(title)
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                NumberField(T.filters.from(title), minimum, Modifier.weight(1f, fill = false), value?.min) { set(it, value?.max) }
                Text("–")
                NumberField(T.filters.to(title), maximum, Modifier.weight(1f, fill = false), value?.max) { set(value?.min, it) }
            }
        }
    }
}

@Composable
private fun NumberField(label: String, limit: Double, modifier: Modifier, value: Double?, change: (Double?) -> Unit) {
    // Half-typed numbers such as "7." stay as they are.
    var typed by remember(value == null) { mutableStateOf(value?.let(::number).orEmpty()) }
    Field(
        typed, {
            typed = it
            change(it.replace(',', '.').toDoubleOrNull())
        }, number(limit), modifier.width(76.dp.scaledWithText).semantics { contentDescription = label },
        keyboard = KeyboardOptions(keyboardType = KeyboardType.Decimal), style = Fonts.subheadline.copy(textAlign = TextAlign.Center), height = 36.dp,
    )
}

@Composable
private fun OptionList(filter: Filter.MultiSelect, value: FilterValue?, change: (FilterValue?) -> Unit, back: () -> Unit) {
    var query by remember { mutableStateOf("") }
    SheetBar(filter.title, { BarIconButton(T.android.back, R.drawable.ic_arrow_back, onClick = back) }, { BarTextButton(T.common.clear, value != null) { change(null) } })
    SearchField(query, { query = it }, T.search.search)
    // Options of one group come one after another.
    val groups = mutableListOf<Pair<String?, MutableList<FilterOption>>>()
    filter.options.filter { it.title.contains(query, ignoreCase = true) }.forEach { option ->
        if (groups.lastOrNull()?.first == option.group && groups.isNotEmpty()) groups.last().second += option else groups += option.group to mutableListOf(option)
    }
    LazyColumn(Modifier.fillMaxWidth(), contentPadding = PaddingValues(bottom = 24.dp)) {
        groups.forEach { (name, options) ->
            group(name) {
                options.forEach { option ->
                    row {
                        val mark = filterOptionState(value, option.id)
                        FormRowLayout(Modifier.semantics { stateDescription = mark.label }, onClick = { change(toggleFilterOption(value, option.id, filter.canExclude)) }) {
                            Text(option.title, Modifier.weight(1f))
                            when (mark) {
                                FilterOptionState.OFF -> Symbol(R.drawable.ic_circle, tint = palette.muted.faded(0.5f))
                                FilterOptionState.INCLUDE -> Symbol(R.drawable.ic_check_circle_fill, tint = palette.mark)
                                FilterOptionState.EXCLUDE -> Symbol(R.drawable.ic_do_not_disturb_on_fill, tint = palette.destructive)
                            }
                        }
                    }
                }
            }
        }
    }
}
