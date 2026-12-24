package party.cleo.vendetta.browse

import party.cleo.vendetta.app.Texts
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.SearchLayout
import party.cleo.vendetta.core.SectionSource
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group

// parity: page.add-section
@Composable
fun AddSectionScreen(tracker: Tracker, ref: PageRef) {
    val app = app
    val perform = LocalPerform.current
    val back = LocalBack.current
    var error by remember { mutableStateOf<CoreException?>(null) }
    val offers = remember(app.pageChanges) { try { app.core.sectionsToAdd(tracker.id, ref) } catch (_: CoreException) { emptyList() } }
    LaunchedEffect(Unit) {
        // What the others have is only known once they were loaded.
        tracker.tabs.filter { it.page.id != ref.id && app.core.cachedPage(tracker.id, it.page) == null }.forEach { tab ->
            if (failure { app.ask { page(tracker.id, tab.page) } } == null) app.pageChanged()
        }
    }
    fun search(title: String = "", source: SectionSource.Search? = null) = perform.open(Place.Own { SearchSectionScreen(tracker, ref, title, source, back) })
    Screen(T.pageEditor.addASection2) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group {
                row { LinkRow(T.pageEditor.fromASearch) { search() } }
                row { LinkRow(T.pageEditor.fromCode) { perform.open(Place.Own { SectionScreen(tracker, ref, null, back) }) } }
            }
            // In the order they come.
            offers.groupBy { it.place }.forEach { (place, offers) ->
                group(place) {
                    offers.forEach { offer ->
                        row {
                            when (val source = offer.source) {
                                is SectionSource.Search -> LinkRow(offer.title) { search(offer.title, source) }
                                is SectionSource.Library, is SectionSource.Borrowed -> ButtonRow(offer.title) {
                                    try {
                                        app.core.addSection(tracker.id, ref, offer.title, source)
                                        app.pageChanged()
                                        back()
                                    } catch (e: CoreException) { error = e }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    ErrorDialog(error) { error = null }
}

@Composable
private fun SearchSectionScreen(tracker: Tracker, ref: PageRef, name: String, from: SectionSource.Search?, done: () -> Unit) {
    val app = app
    val back = LocalBack.current
    var title by remember { mutableStateOf(name) }
    var query by remember { mutableStateOf(from?.query.orEmpty()) }
    var filters by remember { mutableStateOf(from?.filters.orEmpty()) }
    var layout by remember { mutableStateOf(SearchLayout.COVERS) }
    var available by remember { mutableStateOf(emptyList<Filter>()) }
    var isFiltering by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    suspend fun load(chosen: Filters) { failure { available = app.ask { searchFilters(tracker.id, chosen) } } }
    LaunchedEffect(Unit) { load(filters) }
    Screen(T.pageEditor.fromASearch2, actions = {
        BarButton(T.common.add, query.isNotEmpty() || filters.isNotEmpty()) {
            try {
                app.core.addSection(tracker.id, ref, title, SectionSource.Search(query, filters, layout))
                app.pageChanged()
                back()
                done()
            } catch (e: CoreException) { error = e }
        }
    }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group { row { TextRow(T.pageEditor.title, title, T.pageEditor.mySection) { title = it } } }
            group {
                row { TextRow(T.pageEditor.searchFor, query, T.pageEditor.anything, KeyboardOptions(autoCorrectEnabled = false)) { query = it } }
                row { LinkRow(T.pageEditor.filters, detail = if (filters.isEmpty()) T.pageEditor.none else "${filters.size}", enabled = available.isNotEmpty()) { isFiltering = true } }
            }
            group(footer = T.pageEditor.itGoesOnForAs.takeIf { layout == SearchLayout.GRID }) {
                row { ChoiceRow(T.pageEditor.showAs, layout, SearchLayout.entries.map { it to Texts.said(it.label()) }) { layout = it } }
            }
        }
    }
    if (isFiltering) FilterSheet(available, filters, { filters = it }, tracker.leadingFilter, ::load) { isFiltering = false }
    ErrorDialog(error) { error = null }
}

@Composable
private fun TextRow(label: String, text: String, hint: String, keyboard: KeyboardOptions = KeyboardOptions.Default, change: (String) -> Unit) = FormLine {
    Text(label)
    Field(text, change, hint, Modifier.weight(1f).semantics { contentDescription = label }, keyboard = keyboard, style = Fonts.body.copy(textAlign = TextAlign.End), height = 36.dp)
}
