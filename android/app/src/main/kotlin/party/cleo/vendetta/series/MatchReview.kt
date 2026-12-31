package party.cleo.vendetta.series

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.Route
import party.cleo.vendetta.app.Stack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.short
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.color
import party.cleo.vendetta.sources.SiteCheck

/** A series from one place that has to be found in another. */
class MatchRow(val id: String, val title: String, val cover: String?, val detail: String)

class MatchOption<T>(val id: String, val title: String, val cover: String?, val detail: String, val value: T)

/** When it is certain, the first one is it. */
class MatchResult<T>(val isCertain: Boolean, val options: List<MatchOption<T>>)

/** Some of what was found, by what finishing does to it. The ids of the rows, each with a text in place of its own. */
class MatchGroup(val title: String, val details: Map<String, String?>)

/** Many series that are looked up, and what was picked for them. */
class MatchModel<T>(
    val title: String,
    /** "Import" or "Move". */
    val confirmLabel: String,
    /** Asks whether to go on with so many. */
    val confirmationText: (Int) -> String,
    val from: String,
    val to: String,
    val rows: List<MatchRow>,
    /** What to know before agreeing. */
    val warning: String = "",
    private val findMatch: suspend (String) -> MatchResult<T>,
    val search: suspend (String) -> List<MatchOption<T>>,
    /** Remembers a choice for the next time, with everything that was found for the row. */
    private val savePick: (String, MatchResult<T>, T?) -> Unit = { _, _, _ -> },
    /** Divides what was found. Without it, that is one section. */
    private val compare: suspend (Map<String, T>) -> List<MatchGroup> = { emptyList() },
    /** Says it by how many were picked and how many stay out, in place of `warning`. */
    val explain: ((picked: Int, left: Int) -> String)? = null,
    val finish: suspend (Map<String, T>) -> Unit,
) {
    val results = mutableStateMapOf<String, MatchResult<T>>()
    /** Without one it stays out. */
    val selections = mutableStateMapOf<String, MatchOption<T>>()
    var error by mutableStateOf<CoreException?>(null)
        private set
    val isSearching get() = results.size < rows.size
    var groups by mutableStateOf(emptyList<MatchGroup>())
        private set

    fun pick(id: String, option: MatchOption<T>?) {
        if (option == null) selections.remove(id) else selections[id] = option
        results[id]?.let { savePick(id, it, option?.value) }
    }
    suspend fun updateGroups() { groups = compare(selections.mapValues { it.value.value }) }

    suspend fun findMatches() {
        error = null
        val left = ArrayDeque(rows.map { it.id }.filter { it !in results })
        coroutineScope {
            // A few side by side.
            repeat(3) {
                launch {
                    while (error == null) {
                        val id = left.removeFirstOrNull() ?: break
                        val problem = failure {
                            val answer = findMatch(id)
                            results[id] = answer
                            if (answer.isCertain) selections[id] = answer.options.first()
                        }
                        // One that can't be looked up shouldn't hold up the others. It can still be searched for.
                        if (problem != null) { if (describeError(problem).isItemSpecific) results[id] = MatchResult(false, emptyList()) else error = problem }
                    }
                }
            }
        }
    }
}

/** Lets the user check what isn't certain before anything changes. */
@Composable
fun <T> MatchReview(model: MatchModel<T>) {
    var retryCount by remember { mutableIntStateOf(0) }
    // Goes on while one of them is being picked, which is why these screens have their own stack.
    LaunchedEffect(retryCount) { model.findMatches() }
    val routes = remember { mutableStateListOf(Route(Place.Own { MatchList(model) { retryCount += 1 } })) }
    Stack(routes, LocalBack.current) { place -> (place as? Place.Own)?.content() }
}

@Composable
private fun <T> MatchList(model: MatchModel<T>, retry: () -> Unit) {
    val app = app
    val back = LocalBack.current
    val perform = LocalActionHandler.current
    var asks by remember { mutableStateOf(false) }
    var isFinishing by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val answers = model.results
    val picks = model.selections
    val left = model.rows.size - picks.size
    val chosen = if (model.isSearching) null else picks.mapValues { it.value.id }
    LaunchedEffect(chosen) { if (chosen != null) failure { model.updateGroups() }?.let { error = it } }
    Screen(model.title, actions = {
        if (isFinishing) CircularProgressIndicator(Modifier.padding(end = Sizes.margin).size(24.dp), strokeWidth = 2.dp)
        else BarTextButton(model.confirmLabel, !model.isSearching && picks.isNotEmpty()) { asks = true }
    }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            fun section(title: String, rows: List<MatchRow>, details: Map<String, String?> = emptyMap()) {
                if (rows.isNotEmpty()) group("$title · ${rows.size}") {
                    rows.forEach { row ->
                        row {
                            val pick = picks[row.id]
                            FormRowLayout(onClick = { 
                                perform.open(Place.Own {
                                    MatchChoice(row, model.from, model.to, model.results[row.id]?.options.orEmpty(), model.selections[row.id], T.matching.leaveThisOneOut, model.search) { model.pick(row.id, it) }
                                })
                            }) {
                                SeriesLine(pick?.cover ?: row.cover, pick?.title ?: row.title, details[row.id] ?: row.detail, Modifier.weight(1f))
                                Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                            }
                        }
                    }
                }
            }
            if (model.isSearching) progress(model, retry)
            val (found, open) = model.rows.filter { it.id in answers }.partition { it.id in picks }
            val (unsure, missing) = open.partition { answers.getValue(it.id).options.isNotEmpty() }
            section(T.matching.checkThese, unsure)
            section(T.matching.notFound, missing)
            // Seldom right.
            val twice = picks.values.groupingBy { it.id }.eachCount().filterValues { it > 1 }.keys
            val (doubtful, single) = found.partition { picks.getValue(it.id).id in twice }
            section(T.matching.sameOneTwice, doubtful)
            model.groups.forEach { group -> section(group.title, single.filter { it.id in group.details }, group.details) }
            section(T.matching.found, single.filter { row -> model.groups.none { row.id in it.details } })
        }
    }
    val explanation = model.explain?.invoke(picks.size, left) ?: Texts.joinSentences(if (left > 0) T.matching.stayOut(left) else null, model.warning)
    if (asks) ConfirmDialog(model.confirmationText(picks.size), explanation, model.confirmLabel, destructive = false, onClosed = { asks = false }) {
        isFinishing = true
        app.scope.launch {
            error = failure { model.finish(picks.mapValues { it.value.value }) }
            isFinishing = false
            if (error == null) back()
        }
    }
    ErrorDialog(error) { error = null }
}

private fun LazyListScope.progress(model: MatchModel<*>, retry: () -> Unit) = group {
    val done = model.results.size
    val all = model.rows.size
    row {
        Column(Modifier.fillMaxWidth().padding(16.dp), Arrangement.spacedBy(8.dp)) {
            LinearProgressIndicator({ done.toFloat() / all }, Modifier.fillMaxWidth(), palette.mark, palette.fill, drawStopIndicator = {})
            Text(T.matching.progress(number = done, total = all, name = model.to), style = Fonts.footnote.digits, color = palette.muted)
            model.error?.let { Text(it.short, style = Fonts.footnote, color = palette.muted) }
        }
    }
    model.error?.let { error ->
        row {
            val app = app
            ButtonRow(if (error.check == null) T.common.tryAgain else T.common.openCheck) {
                app.scope.launch {
                    SiteCheck.open(error.check)
                    retry()
                }
            }
        }
    }
}

/** Which one it is. */
@Composable
fun <T> MatchChoice(
    row: MatchRow, from: String, to: String, options: List<MatchOption<T>>, pick: MatchOption<T>?,
    /** What picking none of them is called. */
    removal: String,
    search: suspend (String) -> List<MatchOption<T>>, choose: (MatchOption<T>?) -> Unit,
) {
    val back = LocalBack.current
    var query by remember { mutableStateOf("") }
    var found by remember { mutableStateOf<List<MatchOption<T>>?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    LaunchedEffect(query) {
        error = null
        if (query.isBlank()) return@LaunchedEffect run { found = null }
        delay(400)
        error = failure { found = search(query.trim()) }
    }
    val shown = found ?: options
    Screen(T.matching.whichOneIsIt, below = { SearchField(query, { query = it }, T.matching.search(to)) }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(T.matching.inPlace(from)) { row { FormRowLayout { SeriesLine(row.cover, row.title, row.detail) } } }
            val note = error?.short ?: T.matching.nothingFoundSearchForAnother.takeIf { shown.isEmpty() }
            group(T.matching.onPlace(to)) {
                if (note != null) row { FormRowLayout { Text(note, style = Fonts.footnote, color = palette.muted) } }
                shown.forEach { option ->
                    row {
                        FormRowLayout(onClick = {
                            choose(option)
                            back()
                        }) {
                            SeriesLine(option.cover, option.title, option.detail, Modifier.weight(1f))
                            if (option.id == pick?.id) Symbol(R.drawable.ic_check, T.matching.chosen, tint = palette.link)
                        }
                    }
                }
            }
            if (pick != null) group {
                row {
                    ButtonRow(removal, destructive = true) {
                        choose(null)
                        back()
                    }
                }
            }
        }
    }
}
