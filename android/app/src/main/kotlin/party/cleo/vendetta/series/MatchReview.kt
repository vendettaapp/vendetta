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
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.Route
import party.cleo.vendetta.app.Stack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.host
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.reader.name
import party.cleo.vendetta.settings.color
import party.cleo.vendetta.sources.SiteCheck

/** A series from one place that has to be found in another. */
class MatchRow(val id: String, val title: String, val cover: String?, val detail: String)

class MatchOption<T>(val id: String, val title: String, val cover: String?, val detail: String, val value: T)

/** When it is certain, the first one is it. */
class MatchAnswer<T>(val isCertain: Boolean, val options: List<MatchOption<T>>)

/** Many series that are looked up, and what was picked for them. */
class MatchModel<T>(
    val title: String,
    /** "Import" or "Move". */
    val verb: String,
    /** Asks whether to go on with so many. */
    val question: (Int) -> String,
    val from: String,
    val to: String,
    val rows: List<MatchRow>,
    /** What to know before agreeing. */
    val note: String,
    private val look: suspend (String) -> MatchAnswer<T>,
    val search: suspend (String) -> List<MatchOption<T>>,
    val finish: suspend (Map<String, T>) -> Unit,
) {
    val answers = mutableStateMapOf<String, MatchAnswer<T>>()
    /** Without one it stays out. */
    val picks = mutableStateMapOf<String, MatchOption<T>>()
    var error by mutableStateOf<CoreException?>(null)
        private set
    val isLooking get() = answers.size < rows.size

    suspend fun lookUp() {
        error = null
        val left = ArrayDeque(rows.map { it.id }.filter { it !in answers })
        coroutineScope {
            // A few side by side.
            repeat(3) {
                launch {
                    while (error == null) {
                        val id = left.removeFirstOrNull() ?: break
                        val problem = failure {
                            val answer = look(id)
                            answers[id] = answer
                            if (answer.isCertain) picks[id] = answer.options.first()
                        }
                        when (problem) {
                            null -> {}
                            // One that can't be looked up shouldn't hold up the others. It can still be searched for.
                            is CoreException.Http, is CoreException.Plugin, is CoreException.Internal -> answers[id] = MatchAnswer(false, emptyList())
                            is CoreException.Network, is CoreException.Challenge, is CoreException.RateLimited, is CoreException.LoginRequired,
                            is CoreException.MissingPermission, is CoreException.Cancelled, is CoreException.Incompatible -> error = problem
                        }
                    }
                }
            }
        }
    }
}

/** Lets the reader check what isn't certain before anything changes. */
@Composable
fun <T> MatchReview(model: MatchModel<T>) {
    var attempt by remember { mutableIntStateOf(0) }
    // Goes on while one of them is being picked, which is why these screens have their own stack.
    LaunchedEffect(attempt) { model.lookUp() }
    val routes = remember { mutableStateListOf(Route(Place.Own { MatchList(model) { attempt += 1 } })) }
    Stack(routes, LocalBack.current) { place -> (place as? Place.Own)?.content() }
}

@Composable
private fun <T> MatchList(model: MatchModel<T>, retry: () -> Unit) {
    val app = app
    val back = LocalBack.current
    val perform = LocalPerform.current
    var asks by remember { mutableStateOf(false) }
    var isFinishing by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val answers = model.answers
    val picks = model.picks
    val left = model.rows.size - picks.size
    Screen(model.title, actions = {
        if (isFinishing) CircularProgressIndicator(Modifier.padding(end = Sizes.margin).size(24.dp), strokeWidth = 2.dp)
        else BarButton(model.verb, !model.isLooking && picks.isNotEmpty()) { asks = true }
    }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            fun section(title: String, rows: List<MatchRow>) {
                if (rows.isNotEmpty()) group("$title · ${rows.size}") {
                    rows.forEach { row ->
                        row {
                            val pick = picks[row.id]
                            FormLine(onClick = { 
                                perform.open(Place.Own {
                                    MatchChoice(row, model.from, model.to, model.answers[row.id]?.options.orEmpty(), model.picks[row.id], T.matching.leaveThisOneOut, model.search) {
                                        if (it == null) model.picks.remove(row.id) else model.picks[row.id] = it
                                    }
                                })
                            }) {
                                SeriesLine(pick?.cover ?: row.cover, pick?.title ?: row.title, row.detail, Modifier.weight(1f))
                                Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                            }
                        }
                    }
                }
            }
            if (model.isLooking) progress(model, retry)
            val (found, open) = model.rows.filter { it.id in answers }.partition { it.id in picks }
            val (unsure, missing) = open.partition { answers.getValue(it.id).options.isNotEmpty() }
            section(T.matching.checkThese, unsure)
            section(T.matching.notFound, missing)
            section(T.matching.found, found)
        }
    }
    if (asks) Confirm(model.question(picks.size), Texts.sentences(if (left > 0) T.matching.stayOut(left) else null, model.note), model.verb, destructive = false, onClosed = { asks = false }) {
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
    val done = model.answers.size
    val all = model.rows.size
    row {
        Column(Modifier.fillMaxWidth().padding(16.dp), Arrangement.spacedBy(8.dp)) {
            LinearProgressIndicator({ done.toFloat() / all }, Modifier.fillMaxWidth(), palette.primary, palette.fill, drawStopIndicator = {})
            Text(T.matching.progress(number = done, total = all, name = model.to), style = Fonts.footnote.digits, color = palette.muted)
            model.error?.let { Text(it.detail, style = Fonts.footnote, color = palette.muted) }
        }
    }
    model.error?.let { error ->
        row {
            ButtonRow(if (error.check == null) T.common.tryAgain else T.common.openCheck) {
                SiteCheck.allow(error.check?.host())
                retry()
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
            group(T.matching.inPlace(from)) { row { FormLine { SeriesLine(row.cover, row.title, row.detail) } } }
            val note = error?.detail ?: T.matching.nothingFoundSearchForAnother.takeIf { shown.isEmpty() }
            group(T.matching.onPlace(to)) {
                if (note != null) row { FormLine { Text(note, style = Fonts.footnote, color = palette.muted) } }
                shown.forEach { option ->
                    row {
                        FormLine(onClick = {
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
