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
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.FilterMark
import party.cleo.vendetta.core.FilterOption
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.filterMark
import party.cleo.vendetta.core.filterSummary
import party.cleo.vendetta.core.markFilter
import party.cleo.vendetta.design.AskText
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.IconAction
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.withText

private fun number(value: Double) = value.toBigDecimal().stripTrailingZeros().toPlainString()

/** Edits a copy; results change when the sheet is applied. */
// parity: search.filters
@Composable
fun FilterSheet(
    available: List<Filter>, filters: Filters, apply: (Filters) -> Unit,
    /** Decides which others there are. */
    leading: String? = null, load: suspend (Filters) -> Unit = {},
    /** Puts them away under a name. */
    keep: ((Filters, String) -> Unit)? = null,
    onClosed: () -> Unit,
) {
    var draft by remember { mutableStateOf(filters) }
    var chosen by remember { mutableStateOf(leading?.let { filters[it] }) }
    val now = leading?.let { draft[it] }
    LaunchedEffect(now) {
        if (now == chosen) return@LaunchedEffect
        chosen = now
        draft = draft.filterKeys { it == leading }
        load(draft)
    }
    var opened by remember { mutableStateOf<Filter.MultiSelect?>(null) }
    var isNaming by remember { mutableStateOf(false) }
    Sheet(onClosed) { close ->
        val list = opened
        if (list != null) {
            BackHandler { opened = null }
            OptionList(list, draft[list.id], { draft = draft.with(list.id, it) }) { opened = null }
        } else {
            SheetBar(
                T.filters.filters,
                { BarButton(T.common.reset, draft.isNotEmpty()) { draft = emptyMap() } },
                { BarButton(T.filters.apply) { apply(draft); close() } },
            )
            LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
                group {
                    available.forEach { filter ->
                        row { FilterRow(filter, draft[filter.id], { draft = draft.with(filter.id, it) }) { opened = it } }
                    }
                }
                // parity: library.own-shelves
                if (keep != null) group(footer = T.filters.itStandsNextToYour) {
                    row { ButtonRow(T.filters.saveAsShelf, enabled = draft.isNotEmpty()) { isNaming = true } }
                }
            }
            if (isNaming && keep != null) AskText(T.filters.newShelf, button = T.common.save, placeholder = T.theme.name, onClosed = { isNaming = false }) {
                keep(draft, it.trim())
                close()
            }
        }
    }
}

@Composable
private fun FilterRow(filter: Filter, value: FilterValue?, change: (FilterValue?) -> Unit, open: (Filter.MultiSelect) -> Unit) = when (filter) {
    is Filter.Note -> FormLine { Text(filter.text, style = Fonts.footnote, color = palette.muted) }
    is Filter.Text -> FormLine {
        Field((value as? FilterValue.Text)?.value.orEmpty(), { change(if (it.isEmpty()) null else FilterValue.Text(it)) }, filter.title, clears = true)
    }
    is Filter.Toggle -> SwitchRow(filter.title, value == FilterValue.Toggle(true)) { change(if (it) FilterValue.Toggle(true) else null) }
    is Filter.Select -> ChoiceRow(
        filter.title, (value as? FilterValue.Select)?.value ?: filter.options.firstOrNull()?.id, filter.options.map { it.id to it.title },
    ) { change(choice(filter, it)) }
    is Filter.Range -> RangeRow(filter.title, filter.min, filter.max, value as? FilterValue.Range, change)
    is Filter.MultiSelect ->
        if (filter.options.size > 12) LinkRow(filter.title, detail = filterSummary(value)) { open(filter) }
        else Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), Arrangement.spacedBy(10.dp)) {
            Text(filter.title)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Sizes.chipGap), verticalArrangement = Arrangement.spacedBy(Sizes.chipGap)) {
                filter.options.forEach { option ->
                    val mark = filterMark(value, option.id)
                    ChipBox(mark != FilterMark.OFF, if (mark == FilterMark.EXCLUDE) palette.destructive else null, onClick = { change(markFilter(value, option.id, filter.canExclude)) }) {
                        Text(option.title, Modifier.semantics { stateDescription = mark.label }, textDecoration = if (mark == FilterMark.EXCLUDE) TextDecoration.LineThrough else null)
                    }
                }
            }
        }
}

private val FilterMark.label
    get() = when (this) {
        FilterMark.OFF -> ""
        FilterMark.INCLUDE -> T.filters.included2
        FilterMark.EXCLUDE -> T.filters.excluded2
    }

@Composable
private fun RangeRow(title: String, low: Double, high: Double, value: FilterValue.Range?, change: (FilterValue?) -> Unit) {
    fun set(min: Double?, max: Double?) = change(if (min == null && max == null) null else FilterValue.Range(min, max))
    FormLine {
        // Large text puts the numbers below the name.
        FlowRow(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            Text(title)
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                NumberField(T.filters.from(title), low, value?.min) { set(it, value?.max) }
                Text("–")
                NumberField(T.filters.to(title), high, value?.max) { set(value?.min, it) }
            }
        }
    }
}

@Composable
private fun NumberField(label: String, limit: Double, value: Double?, change: (Double?) -> Unit) {
    // Half-typed numbers such as "7." stay as they are.
    var typed by remember(value == null) { mutableStateOf(value?.let(::number).orEmpty()) }
    Field(
        typed, {
            typed = it
            change(it.replace(',', '.').toDoubleOrNull())
        }, number(limit), Modifier.width(76.dp.withText).semantics { contentDescription = label },
        keyboard = KeyboardOptions(keyboardType = KeyboardType.Decimal), style = Fonts.subheadline.copy(textAlign = TextAlign.Center), height = 36.dp,
    )
}

@Composable
private fun OptionList(filter: Filter.MultiSelect, value: FilterValue?, change: (FilterValue?) -> Unit, back: () -> Unit) {
    var query by remember { mutableStateOf("") }
    SheetBar(filter.title, { IconAction(T.android.back, R.drawable.ic_arrow_back, onClick = back) }, { BarButton(T.common.clear, value != null) { change(null) } })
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
                        val mark = filterMark(value, option.id)
                        FormLine(Modifier.semantics { stateDescription = mark.label }, onClick = { change(markFilter(value, option.id, filter.canExclude)) }) {
                            Text(option.title, Modifier.weight(1f))
                            when (mark) {
                                FilterMark.OFF -> Symbol(R.drawable.ic_circle, tint = palette.muted.copy(alpha = 0.5f))
                                FilterMark.INCLUDE -> Symbol(R.drawable.ic_check_circle_fill, tint = palette.primary)
                                FilterMark.EXCLUDE -> Symbol(R.drawable.ic_do_not_disturb_on_fill, tint = palette.destructive)
                            }
                        }
                    }
                }
            }
        }
    }
}
